//! Ogg files (Vorbis, Opus and FLAC inside; and Ogg video, Theora with its sound) and CAF
//! files, as `src/media/audiofile.rs` read them until 30 December 2026, word for word, with
//! what the Ogg video reader leaned on out of the Theora decoder (`src/media/theora.rs`: the
//! first header and the bits it's read by), kept to hold the program in Bravo to
//! (`src/media/ogg.bravo`, `src/media/caf.bravo`).

use super::flacfile::StreamInfo;
use super::songs::micros;
use super::{ACodec, AudioInfo, Demux, Info, Packet, Read, VCodec, VideoInfo};

// ---- Out of the Theora decoder ---------------------------------------------------------------------

struct Br<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Br<'_> {
    /// `n` bits (up to 32).
    fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let i = self.pos >> 3;
        let mut v = 0u64;
        for k in 0..5 {
            v = v << 8 | *self.d.get(i + k).unwrap_or(&0) as u64;
        }
        let s = (self.pos & 7) as u32;
        self.pos += n as usize;
        ((v >> (40 - s - n)) & ((1u64 << n) - 1)) as u32
    }
}

/// What the identification header says.
#[derive(Clone, Copy, Debug)]
pub struct Ident {
    pub vrev: u8,
    /// The coded frame, in macroblocks (16 pixels).
    pub fmbw: usize,
    pub fmbh: usize,
    /// The picture inside it (its y offset counted from the bottom).
    pub picw: usize,
    pub pich: usize,
    pub picx: usize,
    pub picy: usize,
    pub frn: u32,
    pub frd: u32,
    /// Granule positions: bits for the frames since the last key frame.
    pub kfgshift: u32,
    /// 0: 4:2:0, 2: 4:2:2, 3: 4:4:4.
    pub pf: u32,
}

impl Ident {
    pub fn parse(d: &[u8]) -> Option<Ident> {
        if d.len() < 42 || d[0] != 0x80 || &d[1..7] != b"theora" {
            return None;
        }
        let mut b = Br { d: &d[7..], pos: 0 };
        let (vmaj, vmin, vrev) = (b.read(8), b.read(8), b.read(8));
        if vmaj != 3 || vmin != 2 {
            return None;
        }
        let fmbw = b.read(16) as usize;
        let fmbh = b.read(16) as usize;
        let picw = b.read(24) as usize;
        let pich = b.read(24) as usize;
        let picx = b.read(8) as usize;
        let picy = b.read(8) as usize;
        let frn = b.read(32);
        let frd = b.read(32);
        b.read(24); // pixel aspect ratio
        b.read(24);
        b.read(8); // colour space
        b.read(24); // bit rate
        b.read(6); // quality
        let kfgshift = b.read(5);
        let pf = b.read(2);
        let ok = fmbw > 0 && fmbh > 0 && fmbw <= 1024 && fmbh <= 1024 && picw + picx <= fmbw * 16 && pich + picy <= fmbh * 16 && pf != 1 && picw > 0 && pich > 0;
        ok.then_some(Ident { vrev: vrev as u8, fmbw, fmbh, picw, pich, picx, picy, frn: frn.max(1), frd: frd.max(1), kfgshift, pf })
    }
}

// ---- Ogg ---------------------------------------------------------------------------------------

/// One Ogg page: its header fields, the packet pieces (lacing) and where it ends.
struct Page {
    flags: u8,
    granule: i64,
    serial: u32,
    /// Segment lengths, and the data.
    lacing: Vec<u8>,
    data: Vec<u8>,
    len: u64,
}

fn read_page(read: &mut Read, pos: u64) -> Option<Page> {
    let h = read(pos, 27)?;
    if h.len() < 27 || &h[0..4] != b"OggS" {
        return None;
    }
    let n = h[26] as usize;
    let lacing = read(pos + 27, n)?;
    if lacing.len() < n {
        return None;
    }
    let body: usize = lacing.iter().map(|&l| l as usize).sum();
    let data = read(pos + 27 + n as u64, body)?;
    if data.len() < body {
        return None;
    }
    Some(Page {
        flags: h[5],
        granule: i64::from_le_bytes(h[6..14].try_into().ok()?),
        serial: u32::from_le_bytes(h[14..18].try_into().ok()?),
        lacing,
        data,
        len: 27 + n as u64 + body as u64,
    })
}

/// The next page start at or after `pos`.
fn find_page(read: &mut Read, pos: u64, size: u64) -> Option<u64> {
    let mut p = pos;
    while p < size {
        let d = read(p, 64 * 1024)?;
        if d.len() < 4 {
            return None;
        }
        if let Some(i) = d.windows(4).position(|w| w == b"OggS") {
            return Some(p + i as u64);
        }
        p += d.len() as u64 - 3;
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum OggKind {
    Vorbis,
    Opus,
    Flac,
}

pub struct OggFile {
    info: Info,
    kind: OggKind,
    serial: u32,
    size: u64,
    /// Where the sound pages start (after the headers).
    data_start: u64,
    rate: u32,
    /// Samples to take off the granule positions (Opus's pre-skip).
    preskip: i64,
    pos: u64,
    /// Packets taken from pages but not handed out yet, and a packet being put together
    /// from pieces across pages.
    queue: std::collections::VecDeque<Packet>,
    partial: Vec<u8>,
    /// The granule position at the end of the last page read (time of the next packet).
    last_granule: Option<i64>,
}

impl OggFile {
    pub fn open(read: &mut Read, size: u64) -> Result<OggFile, String> {
        let mut pos = 0;
        let mut kind = None;
        let mut serial = 0;
        let mut headers: Vec<Vec<u8>> = Vec::new();
        let mut partial = Vec::new();
        let mut rate = 48000;
        let mut channels = 2;
        let mut preskip = 0;
        // Read pages until the chosen stream's headers are complete.
        for _ in 0..200 {
            let Some(pg) = read_page(read, pos) else { break };
            pos += pg.len;
            if kind.is_none() && pg.flags & 2 != 0 {
                let d = &pg.data;
                let k = if d.starts_with(b"\x01vorbis") {
                    Some(OggKind::Vorbis)
                } else if d.starts_with(b"OpusHead") {
                    Some(OggKind::Opus)
                } else if d.starts_with(b"\x7FFLAC") {
                    Some(OggKind::Flac)
                } else {
                    None
                };
                if let Some(k) = k {
                    kind = Some(k);
                    serial = pg.serial;
                }
            }
            let Some(k) = kind else { continue };
            if pg.serial != serial {
                continue;
            }
            let mut off = 0;
            for &l in &pg.lacing {
                partial.extend_from_slice(&pg.data[off..off + l as usize]);
                off += l as usize;
                if l < 255 {
                    headers.push(core::mem::take(&mut partial));
                }
            }
            let need = match k {
                OggKind::Vorbis => 3,
                OggKind::Opus => 2,
                OggKind::Flac => {
                    // The first packet says how many header packets follow.
                    headers.first().filter(|h| h.len() >= 9).map(|h| 1 + u16::from_be_bytes([h[7], h[8]]) as usize).unwrap_or(2)
                }
            };
            if headers.len() >= need {
                break;
            }
        }
        let kind = kind.ok_or("This Ogg file has no sound Theos can play")?;
        let codec = match kind {
            OggKind::Vorbis => {
                let h = headers.first().ok_or("This Ogg file can't be read")?;
                if h.len() >= 16 {
                    channels = h[11] as u16;
                    rate = u32::from_le_bytes([h[12], h[13], h[14], h[15]]);
                }
                // The three headers, laced the Xiph way (as Matroska stores them).
                let mut blob = vec![2u8];
                for h in headers.iter().take(2) {
                    let mut n = h.len();
                    while n >= 255 {
                        blob.push(255);
                        n -= 255;
                    }
                    blob.push(n as u8);
                }
                for h in headers.iter().take(3) {
                    blob.extend_from_slice(h);
                }
                ACodec::Vorbis { headers: blob }
            }
            OggKind::Opus => {
                let h = headers.first().ok_or("This Ogg file can't be read")?;
                if h.len() >= 12 {
                    channels = h[9] as u16;
                    preskip = u16::from_le_bytes([h[10], h[11]]) as i64;
                }
                rate = 48000;
                ACodec::Opus { head: h.clone() }
            }
            OggKind::Flac => {
                let h = headers.first().ok_or("This Ogg file can't be read")?;
                // 0x7F "FLAC" major minor count(2) "fLaC" STREAMINFO block (4-byte header + 34)
                let info = h.get(17..17 + 34).ok_or("This Ogg FLAC file can't be read")?.to_vec();
                let si = StreamInfo::parse(&info).ok_or("This Ogg FLAC file can't be read")?;
                rate = si.rate;
                channels = si.channels as u16;
                ACodec::Flac { info }
            }
        };
        // The last page's granule position: how long it is.
        let mut duration_ms = 0;
        let mut back = size.saturating_sub(64 * 1024);
        loop {
            let mut p = back;
            let mut last = None;
            while let Some(q) = find_page(read, p, size) {
                if let Some(pg) = read_page(read, q) {
                    if pg.serial == serial && pg.granule > 0 {
                        last = Some(pg.granule);
                    }
                    p = q + pg.len;
                } else {
                    p = q + 4;
                }
            }
            if let Some(g) = last {
                duration_ms = ((g - preskip).max(0) as u64) * 1000 / rate.max(1) as u64;
                break;
            }
            if back == 0 {
                break;
            }
            back = back.saturating_sub(256 * 1024);
        }
        let info = Info { duration_ms, video: None, audio: Some(AudioInfo { codec, rate, channels: channels.max(1) }) };
        Ok(OggFile { info, kind, serial, size, data_start: pos, rate, preskip, pos, queue: Default::default(), partial: Vec::new(), last_granule: Some(0) })
    }

    /// The granule position of the first page of our stream at or after `pos`, and where it is.
    fn granule_at(&self, read: &mut Read, pos: u64) -> Option<(u64, i64)> {
        let mut p = pos;
        for _ in 0..64 {
            let q = find_page(read, p, self.size)?;
            match read_page(read, q) {
                Some(pg) if pg.serial == self.serial && pg.granule >= 0 => return Some((q, pg.granule)),
                Some(pg) => p = q + pg.len,
                None => p = q + 4,
            }
        }
        None
    }
}

impl Demux for OggFile {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, _read: &mut Read) -> Option<Packet> {
        None
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        while self.queue.is_empty() {
            let pg = loop {
                if self.pos >= self.size {
                    return None;
                }
                match read_page(read, self.pos) {
                    Some(pg) => {
                        self.pos += pg.len;
                        if pg.serial == self.serial {
                            break pg;
                        }
                    }
                    None => self.pos = find_page(read, self.pos + 1, self.size)?,
                }
            };
            // A page starting mid-packet right after a jump: drop the piece.
            if pg.flags & 1 != 0 && self.last_granule.is_none() {
                self.partial.clear();
            }
            let mut off = 0;
            let mut first = true;
            for &l in &pg.lacing {
                self.partial.extend_from_slice(&pg.data[off..off + l as usize]);
                off += l as usize;
                if l < 255 {
                    let data = core::mem::take(&mut self.partial);
                    // The first packet that ends on this page starts where the last page ended.
                    let pts = if first { self.last_granule.map(|g| micros((g - self.preskip).max(0) as u64, self.rate)) } else { None };
                    first = false;
                    if !data.is_empty() {
                        self.queue.push_back(Packet { pts, data, key: true });
                    }
                }
            }
            if pg.granule >= 0 {
                self.last_granule = Some(pg.granule);
            }
        }
        self.queue.pop_front()
    }
    fn seek_video(&mut self, _read: &mut Read, us: i64) -> i64 {
        us
    }
    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        self.queue.clear();
        self.partial.clear();
        let target = us.max(0) as i64 * self.rate as i64 / 1_000_000 + self.preskip;
        if us <= 0 {
            self.pos = self.data_start;
            self.last_granule = Some(0);
            return;
        }
        // Bisect for the last page ending before the target; play from the page after it.
        let (mut lo, mut hi) = (self.data_start, self.size);
        for _ in 0..40 {
            if hi <= lo + 8 * 1024 {
                break;
            }
            let mid = lo + (hi - lo) / 2;
            match self.granule_at(read, mid) {
                Some((p, g)) if g < target => lo = p,
                Some((p, _)) => hi = p.max(lo + 1),
                None => hi = mid,
            }
        }
        match self.granule_at(read, lo) {
            Some((p, g)) if g < target && p > self.data_start => {
                // Start after this page: its granule is the next packet's time.
                let len = read_page(read, p).map(|pg| pg.len).unwrap_or(0);
                self.pos = p + len;
                self.last_granule = Some(g);
            }
            _ => {
                self.pos = self.data_start;
                self.last_granule = Some(0);
            }
        }
        let _ = self.kind;
    }
}

// ---- Ogg video (Theora, with Vorbis or Opus sound) -------------------------------------------------

/// Header packets laced the Xiph way (as Matroska stores them).
fn xiph_lace(headers: &[Vec<u8>]) -> Vec<u8> {
    let mut blob = vec![(headers.len() - 1) as u8];
    for h in &headers[..headers.len() - 1] {
        let mut n = h.len();
        while n >= 255 {
            blob.push(255);
            n -= 255;
        }
        blob.push(n as u8);
    }
    for h in headers {
        blob.extend_from_slice(h);
    }
    blob
}

/// An .ogv file: a Theora stream, and the sound (if any) read by an `OggFile` of its own.
pub struct OgvFile {
    info: Info,
    audio: Option<OggFile>,
    serial: u32,
    size: u64,
    data_start: u64,
    pos: u64,
    queue: std::collections::VecDeque<(i64, Packet)>,
    partial: Vec<u8>,
    /// Granule positions: the key frame's number above this many bits, frames since it below.
    shift: u32,
    /// Theora 3.2.1 and later count frames from 1 in granule positions.
    from_one: bool,
    frn: u32,
    frd: u32,
    /// After a jump: the first page's leftover piece of a packet is dropped, and packets
    /// before this frame are skipped.
    fresh: bool,
    skip_before: i64,
}

impl OgvFile {
    /// Whether an Ogg file holds Theora video (a stream starting with its header).
    pub fn is_video(read: &mut Read) -> bool {
        let mut pos = 0;
        for _ in 0..16 {
            let Some(pg) = read_page(read, pos) else { return false };
            if pg.flags & 2 == 0 {
                return false; // past the streams' first pages
            }
            if pg.data.starts_with(b"\x80theora") {
                return true;
            }
            pos += pg.len;
        }
        false
    }

    pub fn open(read: &mut Read, size: u64) -> Result<OgvFile, String> {
        let bad = || String::from("This video can't be read");
        let mut pos = 0;
        let mut serial = None;
        let mut headers: Vec<Vec<u8>> = Vec::new();
        let mut partial = Vec::new();
        for _ in 0..500 {
            let Some(pg) = read_page(read, pos) else { break };
            pos += pg.len;
            if serial.is_none() && pg.flags & 2 != 0 && pg.data.starts_with(b"\x80theora") {
                serial = Some(pg.serial);
            }
            if serial != Some(pg.serial) {
                continue;
            }
            let mut off = 0;
            for &l in &pg.lacing {
                partial.extend_from_slice(&pg.data[off..off + l as usize]);
                off += l as usize;
                if l < 255 {
                    headers.push(core::mem::take(&mut partial));
                }
            }
            if headers.len() >= 3 {
                break;
            }
        }
        let serial = serial.ok_or_else(bad)?;
        if headers.len() < 3 {
            return Err(bad());
        }
        headers.truncate(3);
        let id = Ident::parse(&headers[0]).ok_or_else(bad)?;
        let mut audio = OggFile::open(read, size).ok();
        let mut me = OgvFile {
            info: Info { duration_ms: 0, video: None, audio: audio.as_mut().and_then(|a| a.info.audio.take()) },
            audio,
            serial,
            size,
            data_start: pos,
            pos,
            queue: Default::default(),
            partial: Vec::new(),
            shift: id.kfgshift,
            from_one: id.vrev >= 1,
            frn: id.frn,
            frd: id.frd,
            fresh: false,
            skip_before: 0,
        };
        // How long: the last page's frame (and the sound's length, if longer).
        let mut last = None;
        let mut p = size.saturating_sub(1 << 20);
        while let Some(q) = find_page(read, p, size) {
            match read_page(read, q) {
                Some(pg) => {
                    if pg.serial == serial && pg.granule > 0 {
                        last = Some(pg.granule);
                    }
                    p = q + pg.len;
                }
                None => p = q + 4,
            }
        }
        let vms = last.map_or(0, |g| ((me.frame_of(g) + 1).max(0) as u64) * 1000 * id.frd as u64 / id.frn as u64);
        let ams = me.audio.as_ref().map_or(0, |a| a.info.duration_ms);
        me.info.duration_ms = vms.max(ams);
        me.info.video = Some(VideoInfo { codec: VCodec::Theora { headers: xiph_lace(&headers) }, width: id.picw as u32, height: id.pich as u32, rotation: 0 });
        Ok(me)
    }

    /// The frame number a granule position names.
    fn frame_of(&self, g: i64) -> i64 {
        let mask = (1i64 << self.shift) - 1;
        (g >> self.shift) + (g & mask) - self.from_one as i64
    }

    fn frame_us(&self, f: i64) -> i64 {
        f.max(0) * 1_000_000 * self.frd as i64 / self.frn as i64
    }

    /// The first page of ours at or after `pos` that ends a packet: where it is, its granule.
    fn granule_at(&self, read: &mut Read, pos: u64) -> Option<(u64, i64, u64)> {
        let mut p = pos;
        for _ in 0..256 {
            let q = find_page(read, p, self.size)?;
            match read_page(read, q) {
                Some(pg) if pg.serial == self.serial && pg.granule >= 0 => return Some((q, pg.granule, pg.len)),
                Some(pg) => p = q + pg.len,
                None => p = q + 4,
            }
        }
        None
    }

    /// The last page of ours whose last finished frame comes before frame `f`.
    fn page_before(&self, read: &mut Read, f: i64) -> Option<(u64, i64)> {
        let (mut lo, mut hi) = (self.data_start, self.size);
        for _ in 0..40 {
            if hi <= lo + 16 * 1024 {
                break;
            }
            let mid = lo + (hi - lo) / 2;
            match self.granule_at(read, mid) {
                Some((p, g, _)) if self.frame_of(g) < f => lo = p,
                Some((p, _, _)) => hi = p.max(lo + 1),
                None => hi = mid,
            }
        }
        let mut best = None;
        let mut p = lo;
        while let Some((q, g, len)) = self.granule_at(read, p) {
            if self.frame_of(g) >= f {
                break;
            }
            best = Some((q, g));
            p = q + len;
        }
        best
    }
}

impl Demux for OgvFile {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, read: &mut Read) -> Option<Packet> {
        loop {
            while let Some((f, p)) = self.queue.pop_front() {
                // After a jump: on from the key frame.
                if self.skip_before > 0 {
                    if f < self.skip_before || !p.key {
                        continue;
                    }
                    self.skip_before = 0;
                }
                return Some(p);
            }
            let pg = loop {
                if self.pos >= self.size {
                    return None;
                }
                match read_page(read, self.pos) {
                    Some(pg) => {
                        self.pos += pg.len;
                        if pg.serial == self.serial {
                            break pg;
                        }
                    }
                    None => self.pos = find_page(read, self.pos + 1, self.size)?,
                }
            };
            let mut done = Vec::new();
            let mut off = 0;
            let mut drop_first = self.fresh && pg.flags & 1 != 0;
            self.fresh = false;
            for &l in &pg.lacing {
                self.partial.extend_from_slice(&pg.data[off..off + l as usize]);
                off += l as usize;
                if l < 255 {
                    let data = core::mem::take(&mut self.partial);
                    if drop_first {
                        drop_first = false;
                        continue;
                    }
                    done.push(data);
                }
            }
            if pg.granule < 0 {
                continue;
            }
            // The page's granule is its last finished packet's frame; count back from it.
            let last = self.frame_of(pg.granule);
            let n = done.len() as i64;
            for (i, data) in done.into_iter().enumerate() {
                if data.first().is_some_and(|&b| b & 0x80 != 0) {
                    continue; // a header
                }
                let f = last - (n - 1 - i as i64);
                let key = data.first().is_some_and(|&b| b & 0x40 == 0);
                self.queue.push_back((f, Packet { pts: Some(self.frame_us(f)), data, key }));
            }
        }
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        self.audio.as_mut()?.next_audio(read)
    }
    fn seek_video(&mut self, read: &mut Read, us: i64) -> i64 {
        self.queue.clear();
        self.partial.clear();
        let target = us.max(0) * self.frn as i64 / (self.frd as i64 * 1_000_000);
        // The key frame at or before the target, as the granule of the last page up to the
        // target names it; reading starts at the last page before that key frame's (its
        // packets are skipped, but one running on into the next page is kept).
        let key = self.page_before(read, target + 1).map_or(0, |(_, g)| ((g >> self.shift) - self.from_one as i64).max(0));
        match if key > 0 { self.page_before(read, key) } else { None } {
            Some((p, _)) => {
                self.pos = p;
                self.fresh = true;
            }
            None => {
                self.pos = self.data_start;
                self.fresh = false;
            }
        }
        self.skip_before = key;
        self.frame_us(key)
    }
    fn seek_audio(&mut self, read: &mut Read, us: i64) {
        if let Some(a) = self.audio.as_mut() {
            a.seek_audio(read, us);
        }
    }
}

// ---- CAF (Apple's Core Audio Format) -----------------------------------------------------------

/// The ES descriptor in an esds box: (object type, decoder-specific info).
fn esds(d: &[u8]) -> Option<(u8, Vec<u8>)> {
    let mut p = 4;
    let mut obj = 0;
    let len_at = |p: &mut usize| -> usize {
        let mut n = 0;
        for _ in 0..4 {
            let Some(&b) = d.get(*p) else { break };
            *p += 1;
            n = (n << 7) | (b & 0x7F) as usize;
            if b & 0x80 == 0 {
                break;
            }
        }
        n
    };
    while p + 2 <= d.len() {
        let tag = d[p];
        p += 1;
        let len = len_at(&mut p);
        match tag {
            0x03 => {
                let flags = *d.get(p + 2)?;
                p += 3;
                if flags & 0x80 != 0 {
                    p += 2;
                }
                if flags & 0x40 != 0 {
                    p += 1 + *d.get(p)? as usize;
                }
                if flags & 0x20 != 0 {
                    p += 2;
                }
            }
            0x04 => {
                obj = *d.get(p)?;
                p += 13;
            }
            0x05 => return Some((obj, d.get(p..p + len)?.to_vec())),
            _ => p += len,
        }
    }
    (obj != 0).then(|| (obj, Vec::new()))
}

/// A .caf file of packets (Apple Lossless, AAC, MP3), found through its packet table.
pub struct CafFile {
    info: Info,
    /// Each packet's place and length.
    packets: Vec<(u64, u32)>,
    frames_per_packet: u32,
    rate: u32,
    next: usize,
}

/// A packet table number: 7 bits a byte, most significant first, the top bit saying more follow.
fn caf_varint(d: &[u8], p: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for _ in 0..9 {
        let b = *d.get(*p)?;
        *p += 1;
        v = v << 7 | (b & 0x7F) as u64;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

impl CafFile {
    pub fn open(read: &mut Read, size: u64) -> Result<Box<dyn Demux>, String> {
        let bad = || String::from("This sound file can't be read");
        let mut pos = 8u64;
        let (mut desc, mut cookie, mut pakt, mut data) = (None, Vec::new(), None, None);
        while pos + 12 <= size {
            let h = read(pos, 12).ok_or_else(bad)?;
            let len = i64::from_be_bytes(h[4..12].try_into().unwrap());
            // -1: the sound goes to the end of the file.
            let len = if len < 0 { size - pos - 12 } else { (len as u64).min(size - pos - 12) };
            match &h[0..4] {
                b"desc" => desc = read(pos + 12, 32),
                b"kuki" => cookie = read(pos + 12, len.min(1 << 16) as usize).unwrap_or_default(),
                b"pakt" => pakt = Some((pos + 12, len)),
                b"data" if len >= 4 => data = Some((pos + 16, len - 4)),
                _ => {}
            }
            pos += 12 + len;
        }
        let d = desc.filter(|d| d.len() >= 32).ok_or_else(bad)?;
        let rate = f64::from_bits(u64::from_be_bytes(d[0..8].try_into().unwrap())) as u32;
        let id = [d[8], d[9], d[10], d[11]];
        let be = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        let (flags, bytes_per_packet, frames_per_packet, channels, bits) = (be(12), be(16), be(20), be(24), be(28));
        let (start, len) = data.ok_or_else(|| String::from("This sound file has no sound in it"))?;
        if rate == 0 || channels == 0 {
            return Err(bad());
        }
        if &id == b"lpcm" {
            let codec = ACodec::Pcm { bits: bits as u16, big_endian: flags & 2 == 0, float: flags & 1 != 0 };
            return super::songs::PcmFile::new(codec, rate, channels as u16, bits as u16, start, len).map(|f| Box::new(f) as Box<dyn Demux>);
        }
        let codec = match &id {
            b"alac" => ACodec::Alac { cookie: cookie.clone() },
            b"aac " => {
                let mut es = vec![0u8; 4];
                es.extend_from_slice(&cookie);
                match esds(&es) {
                    Some((0x40 | 0x66 | 0x67 | 0x68, asc)) if !asc.is_empty() => ACodec::Aac { asc },
                    _ => return Err(String::from("This AAC sound file's settings can't be read")),
                }
            }
            b".mp3" => ACodec::MpegAudio,
            _ => return Err(format!("This CAF file's sound ({}) can't be played yet", String::from_utf8_lossy(&id).trim())),
        };
        // The packets: the table gives each one's length (or all are the same length).
        let mut packets = Vec::new();
        let mut frames = 0u64;
        if bytes_per_packet > 0 {
            let n = len / bytes_per_packet as u64;
            packets.extend((0..n).map(|i| (start + i * bytes_per_packet as u64, bytes_per_packet)));
        } else {
            let (at, plen) = pakt.ok_or_else(bad)?;
            let t = read(at, plen.min(64 << 20) as usize).ok_or_else(bad)?;
            if t.len() < 24 {
                return Err(bad());
            }
            let n = u64::from_be_bytes(t[0..8].try_into().unwrap());
            frames = i64::from_be_bytes(t[8..16].try_into().unwrap()).max(0) as u64;
            let mut p = 24;
            let mut off = start;
            for _ in 0..n {
                let Some(sz) = caf_varint(&t, &mut p) else { break };
                if frames_per_packet == 0 {
                    caf_varint(&t, &mut p);
                }
                if off + sz > start + len {
                    break;
                }
                packets.push((off, sz as u32));
                off += sz;
            }
        }
        let fpp = if frames_per_packet > 0 { frames_per_packet } else { 1024 };
        if frames == 0 {
            frames = packets.len() as u64 * fpp as u64;
        }
        let info = Info { duration_ms: frames * 1000 / rate as u64, video: None, audio: Some(AudioInfo { codec, rate, channels: channels.min(255) as u16 }) };
        Ok(Box::new(CafFile { info, packets, frames_per_packet: fpp, rate, next: 0 }))
    }
}

impl Demux for CafFile {
    fn info(&self) -> &Info {
        &self.info
    }
    fn next_video(&mut self, _read: &mut Read) -> Option<Packet> {
        None
    }
    fn next_audio(&mut self, read: &mut Read) -> Option<Packet> {
        let &(at, len) = self.packets.get(self.next)?;
        let data = read(at, len as usize)?;
        let pts = micros(self.next as u64 * self.frames_per_packet as u64, self.rate);
        self.next += 1;
        Some(Packet { pts: Some(pts), data, key: true })
    }
    fn seek_video(&mut self, _read: &mut Read, us: i64) -> i64 {
        us
    }
    fn seek_audio(&mut self, _read: &mut Read, us: i64) {
        let frame = us.max(0) as u64 * self.rate as u64 / 1_000_000;
        self.next = ((frame / self.frames_per_packet as u64) as usize).min(self.packets.len());
    }
}
