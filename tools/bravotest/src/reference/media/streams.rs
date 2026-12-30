//! MPEG streams, as `src/media/mpegps.rs` (program streams), `src/media/mpegts.rs`
//! (transport streams) and `src/media/es.rs` (what a picture's first bytes say) read them
//! until 30 December 2026, word for word, kept to hold the program in Bravo to
//! (`src/media/mpeg.bravo`). (The two files each had a `Cursor` and a `CHUNK` of their own:
//! the program stream's are `PsCursor` and `PS_CHUNK` here.)

use std::collections::VecDeque;

use super::{ACodec, AudioInfo, Demux, Info, Packet, Read, VCodec, VideoInfo};

// ---- What a picture's first bytes say (`es.rs`) ----------------------------------------------------

/// Start codes (00 00 01) in `d`: the index of the byte after each.
fn start_codes(d: &[u8]) -> impl Iterator<Item = usize> + '_ {
    let mut i = 0;
    core::iter::from_fn(move || {
        while i + 3 <= d.len() {
            if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 {
                i += 3;
                return Some(i);
            }
            i += 1;
        }
        None
    })
}

/// Does this frame (or stream piece) start a picture that can be decoded on its own?
pub fn is_key(codec: &VCodec, d: &[u8]) -> bool {
    match codec {
        VCodec::H264AnnexB => start_codes(d).any(|i| d.get(i).is_some_and(|&b| matches!(b & 0x1F, 5 | 7))),
        VCodec::HevcAnnexB => start_codes(d).any(|i| d.get(i).is_some_and(|&b| matches!((b >> 1) & 0x3F, 16..=21 | 32..=34))),
        VCodec::Mpeg2 { .. } => start_codes(d).any(|i| match d.get(i) {
            Some(0xB3) | Some(0xB8) => true,
            // Picture header: 10 bits of temporal reference, then the type (1 = I).
            Some(0x00) => d.get(i + 2).is_some_and(|&b| (b >> 3) & 7 == 1),
            _ => false,
        }),
        VCodec::Mpeg4 { .. } => start_codes(d).any(|i| match d.get(i) {
            Some(0xB0) | Some(0xB3) => true,
            Some(&b) if (0x20..=0x2F).contains(&b) => true, // VOL header
            Some(0xB6) => d.get(i + 1).is_some_and(|&b| b >> 6 == 0), // I-VOP
            _ => false,
        }),
        _ => true,
    }
}

/// The picture size from an MPEG-1/2 sequence header, if there is one.
pub fn mpeg2_size(d: &[u8]) -> Option<(u32, u32)> {
    let i = start_codes(d).find(|&i| d.get(i) == Some(&0xB3))?;
    let b = d.get(i + 1..i + 4)?;
    Some((((b[0] as u32) << 4) | (b[1] as u32 >> 4), (((b[1] & 15) as u32) << 8) | b[2] as u32))
}

/// What kind of picture data a program stream holds, from its first bytes.
pub fn guess_video(d: &[u8]) -> VCodec {
    for i in start_codes(d) {
        match d.get(i) {
            Some(0xB3) => return VCodec::Mpeg2 { config: Vec::new() },
            Some(0xB0) | Some(0xB5) => return VCodec::Mpeg4 { config: Vec::new() },
            Some(&b) if b & 0x1F == 7 && b & 0x80 == 0 => return VCodec::H264AnnexB,
            _ => {}
        }
    }
    VCodec::Mpeg2 { config: Vec::new() }
}

// ---- Transport streams (`mpegts.rs`) -----------------------------------------------------------------

const CHUNK: usize = 512;

struct Cursor {
    pid: u16,
    /// File offset of the next transport packet to read.
    pos: u64,
    pes: Vec<u8>,
    pts: Option<i64>,
    rai: bool,
    started: bool,
    queue: VecDeque<Packet>,
    done: bool,
    /// After a jump: drop packets before this time (µs).
    skip_before: i64,
}

impl Cursor {
    fn new(pid: u16, pos: u64) -> Cursor {
        Cursor { pid, pos, pes: Vec::new(), pts: None, rai: false, started: false, queue: VecDeque::new(), done: false, skip_before: i64::MIN }
    }
}

pub struct TsDemux {
    info: Info,
    vcodec: Option<VCodec>,
    size: u64,
    /// Packet size (188 or 192) and where the 0x47 sync byte sits in each.
    psize: u64,
    sync: u64,
    first: u64,
    /// First time stamp (90 kHz): time zero.
    pts0: i64,
    v: Option<Cursor>,
    a: Option<Cursor>,
}

/// A 33-bit PES time stamp.
fn pes_ts(b: &[u8]) -> i64 {
    (((b[0] as i64 >> 1) & 7) << 30) | ((b[1] as i64) << 22) | (((b[2] as i64) >> 1) << 15) | ((b[3] as i64) << 7) | ((b[4] as i64) >> 1)
}

/// A PES packet's header: (time stamp, header length) if `d` starts one.
fn pes_header(d: &[u8]) -> Option<(Option<i64>, usize)> {
    if d.len() < 9 || d[0] != 0 || d[1] != 0 || d[2] != 1 {
        return None;
    }
    if d[6] & 0xC0 == 0x80 {
        // MPEG-2 PES.
        let hl = 9 + d[8] as usize;
        let pts = if d[7] & 0x80 != 0 && d.len() >= 14 { Some(pes_ts(&d[9..14])) } else { None };
        return Some((pts, hl.min(d.len())));
    }
    // MPEG-1 PES (program streams): stuffing, buffer size, then the time stamp.
    let mut p = 6;
    while p < d.len() && d[p] == 0xFF {
        p += 1;
    }
    if p < d.len() && d[p] & 0xC0 == 0x40 {
        p += 2;
    }
    match d.get(p).map(|b| b >> 4) {
        Some(2) if d.len() >= p + 5 => Some((Some(pes_ts(&d[p..p + 5])), p + 5)),
        Some(3) if d.len() >= p + 10 => Some((Some(pes_ts(&d[p..p + 5])), p + 10)),
        _ => Some((None, (p + 1).min(d.len()))),
    }
}

impl TsDemux {
    pub fn open(read: &mut Read, size: u64) -> Result<TsDemux, String> {
        let head = read(0, 192 * 8).ok_or("Can't read the file")?;
        let (psize, sync) = if head.len() > 376 && head[0] == 0x47 && head[188] == 0x47 && head[376] == 0x47 {
            (188, 0)
        } else if head.len() > 388 && head[4] == 0x47 && head[196] == 0x47 && head[388] == 0x47 {
            (192, 4)
        } else {
            return Err(String::from("Not an MPEG transport stream"));
        };
        let mut d = TsDemux { info: Info { duration_ms: 0, video: None, audio: None }, vcodec: None, size, psize, sync, first: 0, pts0: 0, v: None, a: None };
        // Program tables from the first few megabytes.
        let mut pmt_pid = None;
        let mut streams: Vec<(u8, u16, Vec<u8>)> = Vec::new();
        let mut pos = 0u64;
        while pos < size.min(8 << 20) && streams.is_empty() {
            let Some(chunk) = read(pos, (psize as usize) * CHUNK) else { break };
            if chunk.is_empty() {
                break;
            }
            for pk in chunk.chunks_exact(psize as usize) {
                let p = &pk[sync as usize..];
                if p[0] != 0x47 || p[1] & 0x40 == 0 {
                    continue;
                }
                let pid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
                let Some(payload) = payload(p) else { continue };
                if payload.is_empty() {
                    continue;
                }
                let sec = &payload[1 + payload[0] as usize..];
                if pid == 0 && pmt_pid.is_none() && sec.len() >= 12 && sec[0] == 0 {
                    // PAT: the first program with a number other than 0.
                    let len = ((((sec[1] & 15) as usize) << 8) | sec[2] as usize).min(sec.len() - 3);
                    let mut i = 8;
                    while i + 4 <= 3 + len - 4 {
                        let prog = ((sec[i] as u16) << 8) | sec[i + 1] as u16;
                        if prog != 0 {
                            pmt_pid = Some((((sec[i + 2] & 0x1F) as u16) << 8) | sec[i + 3] as u16);
                            break;
                        }
                        i += 4;
                    }
                } else if Some(pid) == pmt_pid && sec.len() >= 12 && sec[0] == 2 {
                    let len = ((((sec[1] & 15) as usize) << 8) | sec[2] as usize).min(sec.len() - 3);
                    let pinfo = (((sec[10] & 15) as usize) << 8) | sec[11] as usize;
                    let mut i = 12 + pinfo;
                    while i + 5 <= 3 + len - 4 {
                        let ty = sec[i];
                        let epid = (((sec[i + 1] & 0x1F) as u16) << 8) | sec[i + 2] as u16;
                        let elen = (((sec[i + 3] & 15) as usize) << 8) | sec[i + 4] as usize;
                        let desc = sec.get(i + 5..(i + 5 + elen).min(sec.len())).unwrap_or(&[]).to_vec();
                        streams.push((ty, epid, desc));
                        i += 5 + elen;
                    }
                    break;
                }
            }
            pos += chunk.len() as u64;
        }
        for (ty, pid, desc) in &streams {
            if d.v.is_none() {
                if let Some(c) = video_type(*ty, desc) {
                    d.vcodec = Some(c.clone());
                    d.info.video = Some(VideoInfo { codec: c, width: 0, height: 0, rotation: 0 });
                    d.v = Some(Cursor::new(*pid, 0));
                    continue;
                }
            }
            if d.a.is_none() {
                let c = match audio_type(*ty, desc) {
                    Some(c) => Some(c),
                    // Private data that doesn't say what it is: look at the data itself.
                    None if *ty == 0x06 => d.sniff_audio(read, *pid),
                    None => None,
                };
                if let Some(c) = c {
                    d.info.audio = Some(AudioInfo { codec: c, rate: 0, channels: 2 });
                    d.a = Some(Cursor::new(*pid, 0));
                }
            }
        }
        if d.v.is_none() && d.a.is_none() {
            return Err(String::from("No pictures or sound found in this stream"));
        }
        // Time zero and the length: the first and last time stamps.
        let pid = d.v.as_ref().or(d.a.as_ref()).unwrap().pid;
        let first = d.scan_pts(read, 0, 4 << 20, pid, true);
        let last = d.scan_pts(read, size.saturating_sub(4 << 20), 4 << 20, pid, false);
        if let Some((pts, at)) = first {
            d.pts0 = pts;
            d.first = at;
        }
        if let (Some((a, _)), Some((b, _))) = (first, last) {
            let mut diff = b - a;
            if diff < 0 {
                diff += 1 << 33;
            }
            d.info.duration_ms = (diff / 90) as u64;
        }
        let start = d.first;
        if let Some(v) = d.v.as_mut() {
            v.pos = start;
        }
        if let Some(a) = d.a.as_mut() {
            a.pos = start;
        }
        Ok(d)
    }

    /// What sound format a stream holds, from the start of its first PES packet.
    fn sniff_audio(&self, read: &mut Read, pid: u16) -> Option<ACodec> {
        let data = read(0, 4 << 20)?;
        for pk in data.chunks_exact(self.psize as usize) {
            let p = &pk[self.sync as usize..];
            if p[0] != 0x47 || p[1] & 0x40 == 0 || ((((p[1] & 0x1F) as u16) << 8) | p[2] as u16) != pid {
                continue;
            }
            let pl = payload(p)?;
            let (_, hl) = pes_header(pl)?;
            let b = pl.get(hl..hl + 6)?;
            return match (b[0], b[1]) {
                (0x7F, 0xFE) if b[2] == 0x80 && b[3] == 0x01 => Some(ACodec::Dts),
                (0x0B, 0x77) => Some(if b[5] >> 3 > 10 { ACodec::Eac3 } else { ACodec::Ac3 }),
                (0xFF, x) if x & 0xF6 == 0xF0 => Some(ACodec::AacAdts),
                (0xFF, x) if x & 0xE0 == 0xE0 && x & 0x06 != 0 => Some(ACodec::MpegAudio),
                _ => None,
            };
        }
        None
    }

    /// The first (or last) PES time stamp of `pid` in [from, from + len): (pts, packet offset).
    fn scan_pts(&self, read: &mut Read, from: u64, len: u64, pid: u16, first: bool) -> Option<(i64, u64)> {
        let from = from / self.psize * self.psize;
        let data = read(from, len as usize)?;
        let mut found = None;
        let mut off = 0;
        // Find the sync (the file may be cut mid-packet at the end).
        while off + self.psize as usize * 3 <= data.len() && !(0..3).all(|k| data[off + self.sync as usize + k * self.psize as usize] == 0x47) {
            off += 1;
        }
        for (k, pk) in data[off..].chunks_exact(self.psize as usize).enumerate() {
            let p = &pk[self.sync as usize..];
            if p[0] != 0x47 || p[1] & 0x40 == 0 || ((((p[1] & 0x1F) as u16) << 8) | p[2] as u16) != pid {
                continue;
            }
            if let Some((Some(pts), _)) = payload(p).and_then(pes_header) {
                found = Some((pts, from + off as u64 + k as u64 * self.psize));
                if first {
                    break;
                }
            }
        }
        found
    }

    fn us(&self, pts: i64) -> i64 {
        let mut d = pts - self.pts0;
        if d < -(1 << 32) {
            d += 1 << 33;
        }
        d * 100 / 9
    }

    fn next(&mut self, read: &mut Read, video: bool) -> Option<Packet> {
        let (psize, sync, size) = (self.psize, self.sync, self.size);
        let vcodec = self.vcodec.clone();
        let pts0 = self.pts0;
        let to_us = |pts: i64| {
            let mut d = pts - pts0;
            if d < -(1 << 32) {
                d += 1 << 33;
            }
            d * 100 / 9
        };
        let cur = if video { self.v.as_mut()? } else { self.a.as_mut()? };
        loop {
            while let Some(p) = cur.queue.pop_front() {
                if p.pts.unwrap_or(i64::MAX) >= cur.skip_before {
                    cur.skip_before = i64::MIN;
                    return Some(p);
                }
            }
            if cur.done {
                return None;
            }
            let chunk = read(cur.pos, psize as usize * CHUNK).unwrap_or_default();
            if chunk.len() < psize as usize || cur.pos >= size {
                // End: the PES being put together is the last packet.
                cur.done = true;
                if cur.started && !cur.pes.is_empty() {
                    let data = core::mem::take(&mut cur.pes);
                    let key = !video || cur.rai || vcodec.as_ref().is_some_and(|c| is_key(c, &data));
                    cur.queue.push_back(Packet { pts: cur.pts.map(to_us), data, key });
                }
                continue;
            }
            for pk in chunk.chunks_exact(psize as usize) {
                let p = &pk[sync as usize..];
                if p[0] != 0x47 {
                    continue;
                }
                let pid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
                if pid != cur.pid {
                    continue;
                }
                let Some(pl) = payload(p) else { continue };
                let rai = p[3] & 0x20 != 0 && p[4] > 0 && p[5] & 0x40 != 0;
                if p[1] & 0x40 != 0 {
                    if let Some((pts, hl)) = pes_header(pl) {
                        if cur.started && !cur.pes.is_empty() {
                            let data = core::mem::take(&mut cur.pes);
                            let key = !video || cur.rai || vcodec.as_ref().is_some_and(|c| is_key(c, &data));
                            cur.queue.push_back(Packet { pts: cur.pts.map(to_us), data, key });
                        }
                        cur.started = true;
                        cur.pts = pts;
                        cur.rai = rai;
                        cur.pes.extend_from_slice(&pl[hl..]);
                        continue;
                    }
                }
                if cur.started {
                    cur.pes.extend_from_slice(pl);
                }
            }
            cur.pos += chunk.len() as u64 / psize * psize;
        }
    }

    /// Start the cursor near `us`: guess the place from the bit rate, then find the first
    /// packet there (a key frame for pictures) and check its time, a few times.
    fn seek(&mut self, read: &mut Read, us: i64, video: bool) -> i64 {
        let dur = self.info.duration_ms.max(1) as i64 * 1000;
        let span = self.size.saturating_sub(self.first);
        let mut target = us;
        let mut result = 0;
        for attempt in 0..8 {
            let guess = self.first + (span as i128 * target.clamp(0, dur) as i128 / dur as i128) as u64;
            let pos = guess / self.psize * self.psize;
            let Some(cur) = (if video { self.v.as_mut() } else { self.a.as_mut() }) else { return 0 };
            let pid = cur.pid;
            *cur = Cursor::new(pid, pos);
            // Read packets until a key frame (pictures) or any packet (sound).
            let mut found = None;
            for _ in 0..2000 {
                let Some(p) = self.next(read, video) else { break };
                if p.key {
                    found = Some(p);
                    break;
                }
            }
            let Some(p) = found else {
                // Nothing usable after that point (near the end): aim earlier.
                if target <= 0 {
                    break;
                }
                target -= 2_000_000 * (attempt + 1);
                continue;
            };
            let t = p.pts.unwrap_or(0);
            result = t;
            let cur = if video { self.v.as_mut().unwrap() } else { self.a.as_mut().unwrap() };
            cur.queue.push_front(p);
            if t <= us && us - t < 3_000_000 || target <= 0 {
                break;
            }
            // Too late (or much too early): aim again.
            target -= if t > us { t - us + 1_000_000 } else { -(us - t) / 2 };
        }
        let _ = self.us(0);
        result
    }
}

impl Demux for TsDemux {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, read: &mut Read) -> Option<Packet> {
        self.next(read, true)
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        self.next(read, false)
    }
    fn seek_video(&mut self, read: &mut Read, us: i64) -> i64 {
        if us <= 0 {
            let first = self.first;
            if let Some(v) = self.v.as_mut() {
                *v = Cursor::new(v.pid, first);
            }
            return 0;
        }
        self.seek(read, us, true)
    }
    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        if us <= 0 {
            let first = self.first;
            if let Some(a) = self.a.as_mut() {
                *a = Cursor::new(a.pid, first);
            }
            return;
        }
        self.seek(read, us, false);
        if let Some(a) = self.a.as_mut() {
            a.skip_before = us - 100_000;
        }
    }
}

/// A transport packet's payload (after the adaptation field).
fn payload(p: &[u8]) -> Option<&[u8]> {
    let afc = (p[3] >> 4) & 3;
    match afc {
        1 => Some(&p[4..]),
        3 => {
            let s = 5 + p[4] as usize;
            p.get(s..)
        }
        _ => None,
    }
}

fn has_desc(desc: &[u8], tag: u8) -> bool {
    let mut i = 0;
    while i + 2 <= desc.len() {
        if desc[i] == tag {
            return true;
        }
        i += 2 + desc[i + 1] as usize;
    }
    false
}

fn registration(desc: &[u8]) -> Option<[u8; 4]> {
    let mut i = 0;
    while i + 2 <= desc.len() {
        if desc[i] == 5 && desc[i + 1] >= 4 && i + 6 <= desc.len() {
            return Some([desc[i + 2], desc[i + 3], desc[i + 4], desc[i + 5]]);
        }
        i += 2 + desc[i + 1] as usize;
    }
    None
}

fn video_type(ty: u8, desc: &[u8]) -> Option<VCodec> {
    Some(match ty {
        0x01 | 0x02 => VCodec::Mpeg2 { config: Vec::new() },
        0x10 => VCodec::Mpeg4 { config: Vec::new() },
        0x1B => VCodec::H264AnnexB,
        0x24 => VCodec::HevcAnnexB,
        0xEA => VCodec::Other(String::from("VC-1")),
        0x06 if registration(desc) == Some(*b"HEVC") => VCodec::HevcAnnexB,
        _ => return None,
    })
}

fn audio_type(ty: u8, desc: &[u8]) -> Option<ACodec> {
    Some(match ty {
        0x03 | 0x04 => ACodec::MpegAudio,
        0x0F => ACodec::AacAdts,
        0x11 => ACodec::Other(String::from("AAC (LATM)")),
        0x81 => ACodec::Ac3,
        0x87 => ACodec::Eac3,
        0x82 | 0x85 | 0x86 => ACodec::Dts,
        0x80 => ACodec::Other(String::from("Blu-ray PCM")),
        0x06 if has_desc(desc, 0x6A) || registration(desc) == Some(*b"AC-3") => ACodec::Ac3,
        0x06 if has_desc(desc, 0x7A) || registration(desc) == Some(*b"EAC3") => ACodec::Eac3,
        0x06 if has_desc(desc, 0x7B) => ACodec::Dts,
        0x06 if matches!(registration(desc), Some(r) if &r[..3] == b"DTS") => ACodec::Dts,
        _ => return None,
    })
}

// ---- Program streams (`mpegps.rs`) -------------------------------------------------------------------

const PS_CHUNK: usize = 256 * 1024;

/// Which PES stream (and DVD sub-stream) a cursor follows.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Sid {
    id: u8,
    sub: Option<u8>,
}

struct PsCursor {
    sid: Sid,
    pos: u64,
    data: Vec<u8>,
    pts: Option<i64>,
    started: bool,
    queue: VecDeque<Packet>,
    done: bool,
    skip_before: i64,
}

impl PsCursor {
    fn new(sid: Sid, pos: u64) -> PsCursor {
        PsCursor { sid, pos, data: Vec::new(), pts: None, started: false, queue: VecDeque::new(), done: false, skip_before: i64::MIN }
    }
}

pub struct PsDemux {
    info: Info,
    vcodec: Option<VCodec>,
    size: u64,
    pts0: i64,
    v: Option<PsCursor>,
    a: Option<PsCursor>,
}

/// The next PES packet at or after `p` in `d`: (stream id, start, total length).
/// Pack and system headers are skipped. None = needs more data.
fn next_unit(d: &[u8], mut p: usize) -> Option<(u8, usize, usize)> {
    while p + 6 <= d.len() {
        if !(d[p] == 0 && d[p + 1] == 0 && d[p + 2] == 1) {
            p += 1;
            continue;
        }
        let id = d[p + 3];
        match id {
            0xBA => {
                // Pack header: MPEG-2 (14 bytes + stuffing) or MPEG-1 (12 bytes).
                if p + 14 > d.len() {
                    return None;
                }
                p += if d[p + 4] & 0xC0 == 0x40 { 14 + (d[p + 13] & 7) as usize } else { 12 };
            }
            0xB9 => p += 4,
            0xBB..=0xFF => {
                let len = ((d[p + 4] as usize) << 8) | d[p + 5] as usize;
                return Some((id, p, 6 + len));
            }
            _ => p += 4, // a stray start code inside data
        }
    }
    None
}

/// The payload of a PES packet for `sid`, and its time stamp; None if it isn't that stream.
fn unit_payload(d: &[u8], sid: Sid) -> Option<(Option<i64>, &[u8])> {
    if d.get(3) != Some(&sid.id) {
        return None;
    }
    let (pts, hl) = pes_header(d)?;
    let mut body = &d[hl..];
    if let Some(sub) = sid.sub {
        // Private stream 1: a sub-stream number, then its own small header.
        if body.first() != Some(&sub) {
            return None;
        }
        body = match sub {
            0x80..=0x8F => body.get(4..)?,  // AC-3 / DTS: frames, first access unit
            0xA0..=0xAF => body.get(7..)?,  // LPCM: plus the sound format
            _ => body.get(1..)?,
        };
    }
    Some((pts, body))
}

impl PsDemux {
    pub fn open(read: &mut Read, size: u64) -> Result<PsDemux, String> {
        let head = read(0, (2 << 20).min(size as usize)).ok_or("Can't read the file")?;
        let mut d = PsDemux { info: Info { duration_ms: 0, video: None, audio: None }, vcodec: None, size, pts0: i64::MAX, v: None, a: None };
        let mut p = 0;
        let mut vsid = None;
        let mut asid: Option<(Sid, ACodec, u32, u16)> = None;
        let mut first_video = Vec::new();
        while let Some((id, at, len)) = next_unit(&head, p) {
            if at + len > head.len() {
                break;
            }
            let u = &head[at..at + len];
            if let Some((Some(pts), _)) = pes_header(u) {
                d.pts0 = d.pts0.min(pts);
            }
            match id {
                0xE0..=0xEF if vsid.is_none() => {
                    vsid = Some(Sid { id, sub: None });
                    if let Some((_, body)) = unit_payload(u, Sid { id, sub: None }) {
                        first_video.extend_from_slice(body);
                    }
                }
                0xE0..=0xEF if Some(Sid { id, sub: None }) == vsid && first_video.len() < 64 * 1024 => {
                    if let Some((_, body)) = unit_payload(u, Sid { id, sub: None }) {
                        first_video.extend_from_slice(body);
                    }
                }
                0xC0..=0xDF if asid.is_none() => asid = Some((Sid { id, sub: None }, ACodec::MpegAudio, 0, 2)),
                0xBD if asid.is_none() => {
                    if let Some((_, hl)) = pes_header(u) {
                        let body = &u[hl..];
                        match body.first() {
                            Some(&s @ 0x80..=0x87) => asid = Some((Sid { id, sub: Some(s) }, ACodec::Ac3, 48000, 2)),
                            Some(&s @ 0x88..=0x8F) => asid = Some((Sid { id, sub: Some(s) }, ACodec::Dts, 48000, 2)),
                            Some(&s @ 0xA0..=0xA7) if body.len() > 6 => {
                                let f = body[5];
                                let bits = [16, 20, 24, 0][(f >> 6) as usize];
                                let rate = if f & 0x30 == 0x10 { 96000 } else { 48000 };
                                let ch = (f & 7) as u16 + 1;
                                let codec = if bits == 16 { ACodec::Pcm { bits: 16, big_endian: true, float: false } } else { ACodec::Other(String::from("DVD PCM (20/24-bit)")) };
                                asid = Some((Sid { id, sub: Some(s) }, codec, rate, ch));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            p = at + len;
        }
        if vsid.is_none() && asid.is_none() {
            return Err(String::from("No pictures or sound found in this file"));
        }
        if let Some(s) = vsid {
            let codec = guess_video(&first_video);
            let (w, h) = mpeg2_size(&first_video).unwrap_or((0, 0));
            d.vcodec = Some(codec.clone());
            d.info.video = Some(VideoInfo { codec, width: w, height: h, rotation: 0 });
            d.v = Some(PsCursor::new(s, 0));
        }
        if let Some((s, codec, rate, ch)) = asid {
            d.info.audio = Some(AudioInfo { codec, rate, channels: ch });
            d.a = Some(PsCursor::new(s, 0));
        }
        if d.pts0 == i64::MAX {
            d.pts0 = 0;
        }
        // The length: the last time stamp near the end.
        if let Some(tail) = read(size.saturating_sub(2 << 20), 2 << 20) {
            let mut last = None;
            let mut p = 0;
            while let Some((_, at, len)) = next_unit(&tail, p) {
                if at + len > tail.len() {
                    break;
                }
                if let Some((Some(pts), _)) = pes_header(&tail[at..at + len]) {
                    last = Some(pts);
                }
                p = at + len.max(1);
            }
            if let Some(l) = last {
                d.info.duration_ms = ((l - d.pts0).max(0) / 90) as u64;
            }
        }
        Ok(d)
    }

    fn next(&mut self, read: &mut Read, video: bool) -> Option<Packet> {
        let pts0 = self.pts0;
        let size = self.size;
        let vcodec = self.vcodec.clone();
        let cur = if video { self.v.as_mut()? } else { self.a.as_mut()? };
        let emit = |cur: &mut PsCursor| {
            let data = core::mem::take(&mut cur.data);
            if data.is_empty() {
                return;
            }
            let key = !video || vcodec.as_ref().is_some_and(|c| is_key(c, &data));
            cur.queue.push_back(Packet { pts: cur.pts.map(|t| (t - pts0) * 100 / 9), data, key });
        };
        loop {
            while let Some(p) = cur.queue.pop_front() {
                if p.pts.unwrap_or(i64::MAX) >= cur.skip_before {
                    cur.skip_before = i64::MIN;
                    return Some(p);
                }
            }
            if cur.done {
                return None;
            }
            let chunk = read(cur.pos, PS_CHUNK).unwrap_or_default();
            let mut p = 0;
            let mut progressed = false;
            while let Some((_, at, len)) = next_unit(&chunk, p) {
                if at + len > chunk.len() {
                    break;
                }
                progressed = true;
                if let Some((pts, body)) = unit_payload(&chunk[at..at + len], cur.sid) {
                    if video {
                        // A time stamp starts a new picture; the PES packets after it continue it.
                        if pts.is_some() {
                            if cur.started {
                                emit(cur);
                            }
                            cur.pts = pts;
                            cur.started = true;
                        }
                        if cur.started {
                            cur.data.extend_from_slice(body);
                        }
                    } else if !body.is_empty() {
                        // Sound: each PES packet as it is (the decoder joins frames split between them).
                        cur.queue.push_back(Packet { pts: pts.map(|t| (t - pts0) * 100 / 9), data: body.to_vec(), key: true });
                    }
                }
                p = at + len;
            }
            if !progressed || chunk.len() < 64 {
                cur.done = true;
                if cur.started {
                    emit(cur);
                }
                continue;
            }
            cur.pos += p as u64;
            if cur.pos >= size {
                cur.done = true;
                emit(cur);
            }
        }
    }

    fn seek(&mut self, read: &mut Read, us: i64, video: bool) -> i64 {
        let dur = self.info.duration_ms.max(1) as i64 * 1000;
        let mut target = us;
        let mut result = 0;
        for attempt in 0..8 {
            let pos = (self.size as i128 * target.clamp(0, dur) as i128 / dur as i128) as u64;
            let Some(cur) = (if video { self.v.as_mut() } else { self.a.as_mut() }) else { return 0 };
            let sid = cur.sid;
            *cur = PsCursor::new(sid, pos);
            let mut found = None;
            for _ in 0..3000 {
                let Some(p) = self.next(read, video) else { break };
                if p.key && p.pts.is_some() {
                    found = Some(p);
                    break;
                }
            }
            let Some(p) = found else {
                // Nothing usable after that point (near the end): aim earlier.
                if target <= 0 {
                    break;
                }
                target -= 2_000_000 * (attempt + 1);
                continue;
            };
            let t = p.pts.unwrap_or(0);
            result = t;
            let cur = if video { self.v.as_mut().unwrap() } else { self.a.as_mut().unwrap() };
            cur.queue.push_front(p);
            if t <= us && us - t < 3_000_000 || target <= 0 {
                break;
            }
            target -= if t > us { t - us + 1_000_000 } else { -(us - t) / 2 };
        }
        result
    }
}

impl Demux for PsDemux {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, read: &mut Read) -> Option<Packet> {
        self.next(read, true)
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        self.next(read, false)
    }
    fn seek_video(&mut self, read: &mut Read, us: i64) -> i64 {
        if us <= 0 {
            if let Some(v) = self.v.as_mut() {
                *v = PsCursor::new(v.sid, 0);
            }
            return 0;
        }
        self.seek(read, us, true)
    }
    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        if us <= 0 {
            if let Some(a) = self.a.as_mut() {
                *a = PsCursor::new(a.sid, 0);
            }
            return;
        }
        self.seek(read, us, false);
        if let Some(a) = self.a.as_mut() {
            a.skip_before = us - 100_000;
        }
    }
}
