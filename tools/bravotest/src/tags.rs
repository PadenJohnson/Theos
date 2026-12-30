//! Songs' tags and photos' EXIF in Bravo (`src/parts/tags.bravo`) held against the Rust they
//! replaced on 21 December 2026 (kept in `src/reference/tags.rs`): songs of every kind Theos
//! reads tags from (MP3's ID3 2.2, 2.3 and 2.4 and ID3v1, FLAC, Ogg Vorbis, Opus and FLAC, WAV,
//! AIFF, CAF, M4A), made as programs and phones write them, the songs in this computer's test
//! libraries, each damaged at random, and read with some of their reads failing; JPEGs with
//! EXIF made by cameras' rules, the test libraries' photos, and the same damaged. The part is
//! asked a piece at a time, as Theos asks it (`drive`).

use std::path::Path;

use bravotest::bravo;
use bravotest::bravo::run::{Items, Kept, Packed, Value};
use bravotest::bravo::share::Counted;

use crate::reference::tags as rt;
use crate::six::{part, same, Dice};
use crate::{part_call, Score};

// ---- asking the part ------------------------------------------------------------------------

/// Where a record's field is.
fn field(code: &bravo::code::Code, record: &str, name: &str) -> usize {
    let r = code.records.iter().find(|r| r.name == record).expect("the part's records");
    r.fields.iter().position(|(n, _)| n == name).expect("the record's field")
}

fn get<'a>(v: &'a Value, k: usize) -> &'a Value {
    match v {
        Value::Record(_, f) => &f.0[k],
        _ => &Value::Nothing,
    }
}

fn whole_of(v: &Value) -> i64 {
    if let Value::Whole(w) = v { *w } else { -1 }
}

/// The part asked again and again, a piece more of the file each time, until it has what it
/// needs (`record`: what it says back, "Reading" or "Seen"). Err: it stopped, or kept asking.
pub fn drive(code: &bravo::code::Code, kept: &mut Kept, function: &str, record: &str, size: u64, read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>) -> Result<(Value, usize), String> {
    let piece = code.records.iter().position(|r| r.name == "Piece").expect("Piece") as u32;
    let (more, at, length) = (field(code, record, "more"), field(code, record, "at"), field(code, record, "length"));
    let mut pieces: Vec<Value> = Vec::new();
    let mut asked: Vec<(i64, i64)> = Vec::new();
    for round in 1..=2000 {
        let args = vec![Value::Whole(size as i64), Value::List(Counted::new(Items(pieces.clone())))];
        let v = part_call(code, function, args, kept)?;
        if !matches!(get(&v, more), Value::Truth(true)) {
            return Ok((v, round));
        }
        let (a, n) = (whole_of(get(&v, at)), whole_of(get(&v, length)));
        if a < 0 || n < 0 || asked.contains(&(a, n)) {
            return Err(format!("asked for {} bytes at {} (again, or not a place)", n, a));
        }
        asked.push((a, n));
        let got = read(a as u64, n as usize);
        let fields = vec![Value::Whole(a), Value::Whole(n), Value::Truth(got.is_some()), Value::Bytes(Counted::new(Packed(got.unwrap_or_default())))];
        pieces.push(Value::Record(piece, Counted::new(Items(fields))));
    }
    Err(String::from("asked for more than 2,000 pieces"))
}

/// What's in memory read as Theos reads a file: so many bytes from a place, fewer at the end.
fn reader(b: &[u8]) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
    move |at, n| {
        let s = (at.min(b.len() as u64)) as usize;
        Some(b[s..(s + n.min(b.len() - s))].to_vec())
    }
}

/// The same, with reads failing now and then (the same reads each time: by their place).
fn flaky(b: &[u8], seed: u64) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
    move |at, n| {
        let h = (at ^ (n as u64).rotate_left(17) ^ seed).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 59;
        if h < 4 {
            return None;
        }
        let s = (at.min(b.len() as u64)) as usize;
        Some(b[s..(s + n.min(b.len() - s))].to_vec())
    }
}

fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

fn cover(c: Option<&[u8]>) -> String {
    c.map_or(String::from("no cover"), |b| format!("a cover of {} bytes ({:016x})", b.len(), hash(b)))
}

/// The Rust's tags, written out.
fn rust_said(t: &rt::Tags) -> String {
    let s = |o: &Option<String>| format!("{:?}", o.as_deref().unwrap_or(""));
    format!(
        "{} / {} / {} / {} / {} / {} / {} / {} / {} / {}",
        s(&t.title),
        s(&t.artist),
        s(&t.album),
        s(&t.album_artist),
        s(&t.year),
        t.track.unwrap_or(0),
        t.disc.unwrap_or(0),
        s(&t.genre),
        s(&t.comment),
        cover(t.cover.as_deref())
    )
}

/// The part's, likewise.
fn bravo_said(code: &bravo::code::Code, reading: &Value) -> String {
    let t = get(reading, field(code, "Reading", "tags"));
    let f = |name: &str| get(t, field(code, "Tags", name));
    let s = |name: &str| format!("{:?}", if let Value::Text(x) = f(name) { x.to_string() } else { String::from("?") });
    let picture = match (f("has_cover"), f("cover")) {
        (Value::Truth(true), Value::Bytes(b)) => Some(b.0.clone()),
        (Value::Truth(true), _) => Some(Vec::new()),
        _ => None,
    };
    format!(
        "{} / {} / {} / {} / {} / {} / {} / {} / {} / {}",
        s("title"),
        s("artist"),
        s("album"),
        s("album_artist"),
        s("year"),
        whole_of(f("track")),
        whole_of(f("disc")),
        s("genre"),
        s("comment"),
        cover(picture.as_deref())
    )
}

// ---- songs made -----------------------------------------------------------------------------

fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

fn le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

const WORDS: [&str; 12] = ["Moonlight Sonata", "Ödön's Waltz", "Hey Jude", "  spaced out  ", "Ünïcødé ★ 星", "", "A", "Track\u{0}with nought", "Les Misérables", "😀 smile", "12", "(13)"];
const NUMBERS: [&str; 10] = ["3", "3/12", "03", "+7", "0", "abc", "4294967296", " 5 / 9", "", "12/"];
const DATES: [&str; 8] = ["1987", "2024-05-17", "1999-12-31T10:00", "20", "", "ab", "19é9", "2001"];

fn word(d: &mut Dice) -> &'static str {
    *d.pick(&WORDS)
}

/// A text as ID3 writes it with its encoding byte (0 Latin-1, 1 UTF-16 with a byte-order mark,
/// 2 UTF-16 big-endian, 3 UTF-8), and a nought after it or not.
fn id3_text(t: &str, enc: u8, end: bool, d: &mut Dice) -> Vec<u8> {
    let mut v = vec![enc];
    match enc {
        0 => v.extend(t.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })),
        1 => {
            let little = d.below(3) != 0;
            v.extend_from_slice(if little { &[0xFF, 0xFE] } else { &[0xFE, 0xFF] });
            for u in t.encode_utf16() {
                v.extend_from_slice(&if little { u.to_le_bytes() } else { u.to_be_bytes() });
            }
        }
        2 => t.encode_utf16().for_each(|u| v.extend_from_slice(&u.to_be_bytes())),
        _ => v.extend_from_slice(t.as_bytes()),
    }
    if end {
        v.extend_from_slice(if enc == 1 || enc == 2 { &[0, 0] } else { &[0] });
    }
    v
}

fn picture(d: &mut Dice) -> Vec<u8> {
    let n = [0, 1, 3, 200, 3000, 70_000][d.below(6) as usize];
    let mut p = vec![0xFF, 0xD8, 0xFF, 0xE0];
    p.extend((0..n).map(|i| (i * 7 + 3) as u8));
    p.truncate(n);
    p
}

/// FF followed by nought or a byte from E0 up, as FF 00 before it (ID3's unsynchronisation).
fn unsynced(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, &x) in b.iter().enumerate() {
        out.push(x);
        if x == 0xFF && b.get(i + 1).is_none_or(|&n| n == 0 || n >= 0xE0) {
            out.push(0);
        }
    }
    out
}

fn syncsafe(n: usize) -> [u8; 4] {
    [(n >> 21 & 0x7F) as u8, (n >> 14 & 0x7F) as u8, (n >> 7 & 0x7F) as u8, (n & 0x7F) as u8]
}

/// An ID3v2 tag of version 2, 3 or 4 with frames of every kind Theos reads (and some it
/// doesn't), unsynchronised, with an extended header, compressed frames and padding, by chance.
fn id3v2(d: &mut Dice) -> Vec<u8> {
    let ver = [2u8, 3, 4, 3, 4, 1][d.below(6) as usize];
    let mut frames: Vec<(String, Vec<u8>, u8)> = Vec::new();
    let names: &[(&str, &str)] = &[("TIT2", "TT2"), ("TPE1", "TP1"), ("TALB", "TAL"), ("TPE2", "TP2"), ("TYER", "TYE"), ("TDRC", "TYE"), ("TRCK", "TRK"), ("TPOS", "TPA"), ("TCON", "TCO"), ("COMM", "COM"), ("APIC", "PIC"), ("TXXX", "TXX"), ("TDOR", "TOR")];
    for _ in 0..d.below(12) {
        let (long, short) = *d.pick(names);
        let id = if ver == 2 { short } else { long };
        let enc = d.below(5) as u8;
        let end = d.below(2) == 0;
        let body = match long {
            "TRCK" | "TPOS" => id3_text(d.pick(&NUMBERS), enc, end, d),
            "TYER" | "TDRC" | "TDOR" => id3_text(d.pick(&DATES), enc, end, d),
            "TCON" => id3_text(d.pick(&["(13)", "17", "((5))Rock", "Jazz", "(200)", "+3", "(81)"]), enc, end, d),
            "COMM" => {
                let mut v = vec![enc];
                v.extend_from_slice(b"eng");
                v.extend_from_slice(&id3_text(word(d), enc, true, d)[1..]);
                v.extend_from_slice(&id3_text(word(d), enc, end, d)[1..]);
                v
            }
            "APIC" if ver == 2 => {
                let mut v = vec![enc];
                v.extend_from_slice(b"JPG");
                v.push(3);
                v.extend_from_slice(&id3_text(word(d), enc, true, d)[1..]);
                v.extend(picture(d));
                v
            }
            "APIC" => {
                let mut v = vec![enc];
                v.extend_from_slice(d.pick(&[&b"image/jpeg\0"[..], b"image/png\0", b"\0", b"image/jpeg"]));
                v.push(3);
                v.extend_from_slice(&id3_text(word(d), enc, true, d)[1..]);
                v.extend(picture(d));
                v
            }
            _ => id3_text(word(d), enc, end, d),
        };
        let flags = if d.below(6) == 0 { d.next() as u8 } else { 0 };
        frames.push((String::from(id), body, flags));
    }
    let mut body = Vec::new();
    let mut flags = 0u8;
    if ver >= 3 && d.below(5) == 0 {
        flags |= 0x40;
        if ver == 4 {
            body.extend_from_slice(&syncsafe(6));
            body.extend_from_slice(&[1, 0]);
        } else {
            be32(&mut body, 6);
            body.extend_from_slice(&[0; 6]);
        }
    }
    for (id, mut f, fflags) in frames {
        let mut ff = fflags;
        if ver == 4 && ff & 0x01 != 0 {
            let mut g = syncsafe(f.len()).to_vec();
            g.extend_from_slice(&f);
            f = g;
        }
        if ver == 4 && ff & 0x02 != 0 {
            f = unsynced(&f);
        }
        if ver != 4 {
            ff &= 0xE0;
        }
        body.extend_from_slice(id.as_bytes());
        match ver {
            2 => body.extend_from_slice(&(f.len() as u32).to_be_bytes()[1..]),
            3 => be32(&mut body, f.len() as u32),
            _ => body.extend_from_slice(&syncsafe(f.len())),
        }
        if ver >= 3 {
            body.extend_from_slice(&[0, ff]);
        }
        body.extend_from_slice(&f);
    }
    body.extend(std::iter::repeat_n(0, d.below(3) as usize * 50));
    if ver < 4 && d.below(4) == 0 {
        flags |= 0x80;
        body = unsynced(&body);
    }
    if d.below(10) == 0 {
        flags |= 0x10;
    }
    let mut v = b"ID3".to_vec();
    v.extend_from_slice(&[ver, 0, flags]);
    v.extend_from_slice(&syncsafe(body.len()));
    v.extend(body);
    v
}

fn id3v1(d: &mut Dice) -> Vec<u8> {
    let mut v = b"TAG".to_vec();
    for n in [30, 30, 30, 4, 28] {
        let mut f: Vec<u8> = word(d).chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).take(n).collect();
        f.resize(n, if d.below(3) == 0 { b' ' } else { 0 });
        v.extend(f);
    }
    v.push(if d.below(3) == 0 { 0 } else { 7 });
    v.push(d.below(20) as u8);
    v.push([0, 13, 79, 80, 255, 17][d.below(6) as usize]);
    v
}

fn sound(d: &mut Dice) -> Vec<u8> {
    (0..d.below(3000)).map(|i| (i * 31 % 251) as u8).collect()
}

/// Vorbis comments: a vendor, then "KEY=value" for the tags and pictures.
fn vorbis_comments(d: &mut Dice) -> Vec<u8> {
    let mut items: Vec<Vec<u8>> = Vec::new();
    let keys = ["TITLE", "artist", "Album", "ALBUMARTIST", "ALBUM ARTIST", "DATE", "YEAR", "TRACKNUMBER", "DISCNUMBER", "GENRE", "COMMENT", "DESCRIPTION", "METADATA_BLOCK_PICTURE", "COVERART", "NOEQUALS", "ENCODER"];
    for _ in 0..d.below(10) {
        let k = *d.pick(&keys);
        let value: Vec<u8> = match k {
            "TRACKNUMBER" | "DISCNUMBER" => d.pick(&NUMBERS).as_bytes().to_vec(),
            "DATE" | "YEAR" => d.pick(&DATES).as_bytes().to_vec(),
            "METADATA_BLOCK_PICTURE" => base64(&flac_picture(d)).into_bytes(),
            "COVERART" => {
                let mut b = base64(&picture(d));
                if d.below(5) == 0 {
                    b.insert(b.len() / 2, '!');
                }
                b.into_bytes()
            }
            _ => word(d).as_bytes().to_vec(),
        };
        let mut item = k.as_bytes().to_vec();
        if k != "NOEQUALS" {
            item.push(b'=');
        }
        item.extend(value);
        if d.below(20) == 0 {
            item.extend_from_slice(&[0xC3, 0x28]);
        }
        items.push(item);
    }
    let mut v = Vec::new();
    let vendor = b"Lavf60.3.100";
    le32(&mut v, vendor.len() as u32);
    v.extend_from_slice(vendor);
    le32(&mut v, items.len() as u32);
    for i in items {
        le32(&mut v, i.len() as u32);
        v.extend(i);
    }
    v
}

fn flac_picture(d: &mut Dice) -> Vec<u8> {
    let mut v = Vec::new();
    be32(&mut v, 3);
    let mime = b"image/jpeg";
    be32(&mut v, mime.len() as u32);
    v.extend_from_slice(mime);
    let desc = word(d).as_bytes();
    be32(&mut v, desc.len() as u32);
    v.extend_from_slice(desc);
    v.extend_from_slice(&[0; 16]);
    let p = picture(d);
    be32(&mut v, p.len() as u32 + if d.below(10) == 0 { 5 } else { 0 });
    v.extend(p);
    v
}

fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn flac_blocks(d: &mut Dice) -> Vec<u8> {
    let mut blocks: Vec<(u8, Vec<u8>)> = vec![(0, vec![0; 34])];
    for _ in 0..d.below(5) {
        match d.below(4) {
            0 | 1 => blocks.push((4, vorbis_comments(d))),
            2 => blocks.push((6, flac_picture(d))),
            _ => blocks.push((1, vec![0; d.below(100) as usize])),
        }
    }
    let mut v = b"fLaC".to_vec();
    let n = blocks.len();
    for (i, (kind, b)) in blocks.into_iter().enumerate() {
        v.push(kind | if i + 1 == n { 0x80 } else { 0 });
        v.extend_from_slice(&(b.len() as u32).to_be_bytes()[1..]);
        v.extend(b);
    }
    v.extend(sound(d));
    v
}

/// Packets laid out in Ogg pages (`serial`'s; another stream's pages between, by chance).
fn ogg(packets: &[Vec<u8>], d: &mut Dice) -> Vec<u8> {
    let mut lacing_all: Vec<(u8, usize)> = Vec::new();
    let mut data = Vec::new();
    for p in packets {
        let mut n = p.len();
        loop {
            let l = n.min(255);
            lacing_all.push((l as u8, data.len()));
            n -= l;
            if l < 255 {
                break;
            }
        }
        data.extend_from_slice(p);
    }
    let mut v = Vec::new();
    let mut at = 0;
    let mut k = 0;
    let mut seq = 0u32;
    while k < lacing_all.len() {
        let take = (1 + d.below(40) as usize).min(lacing_all.len() - k);
        let lacing: Vec<u8> = lacing_all[k..k + take].iter().map(|x| x.0).collect();
        let body: usize = lacing.iter().map(|&l| l as usize).sum();
        let page = |serial: u32, seq: u32, lacing: &[u8], body: &[u8]| {
            let mut p = b"OggS".to_vec();
            p.extend_from_slice(&[0, 0]);
            p.extend_from_slice(&[0; 8]);
            le32(&mut p, serial);
            le32(&mut p, seq);
            le32(&mut p, 0);
            p.push(lacing.len() as u8);
            p.extend_from_slice(lacing);
            p.extend_from_slice(body);
            p
        };
        if d.below(8) == 0 {
            v.extend(page(99, 0, &[3], &[1, 2, 3]));
        }
        v.extend(page(7, seq, &lacing, &data[at..at + body]));
        seq += 1;
        at += body;
        k += take;
    }
    v
}

fn ogg_song(d: &mut Dice) -> Vec<u8> {
    let comments = vorbis_comments(d);
    let (ident, comment) = match d.below(3) {
        0 => (b"\x01vorbis".to_vec(), [b"\x03vorbis".to_vec(), comments].concat()),
        1 => (b"OpusHead".to_vec(), [b"OpusTags".to_vec(), comments].concat()),
        _ => (b"\x7FFLAC".to_vec(), [vec![0x84, 0, 0, 0], comments].concat()),
    };
    let mut packets = vec![ident, comment];
    packets.push(sound(d));
    ogg(&packets, d)
}

fn wav(d: &mut Dice) -> Vec<u8> {
    let mut chunks: Vec<(&[u8], Vec<u8>)> = vec![(b"fmt ", vec![0; 16]), (b"data", sound(d))];
    for _ in 0..d.below(3) {
        match d.below(3) {
            0 => {
                let mut info = b"INFO".to_vec();
                for _ in 0..d.below(6) {
                    let id = *d.pick(&[&b"INAM"[..], b"IART", b"IPRD", b"ICRD", b"IGNR", b"ICMT", b"ITRK", b"IPRT", b"ISFT"]);
                    let value: Vec<u8> = if id == b"ITRK" || id == b"IPRT" { d.pick(&NUMBERS).as_bytes().to_vec() } else { word(d).chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect() };
                    info.extend_from_slice(id);
                    le32(&mut info, value.len() as u32);
                    info.extend(&value);
                    if value.len() % 2 == 1 {
                        info.push(0);
                    }
                }
                chunks.push((b"LIST", info));
            }
            1 => chunks.push((if d.below(2) == 0 { b"id3 " } else { b"ID3 " }, id3v2(d))),
            _ => chunks.push((b"junk", vec![1; d.below(9) as usize])),
        }
    }
    if d.below(2) == 0 {
        let last = chunks.len() - 1;
        chunks.swap(1, last);
    }
    let mut body = b"WAVE".to_vec();
    for (id, c) in chunks {
        body.extend_from_slice(id);
        le32(&mut body, c.len() as u32);
        body.extend(&c);
        if c.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut v = b"RIFF".to_vec();
    le32(&mut v, body.len() as u32);
    v.extend(body);
    v
}

fn aiff(d: &mut Dice) -> Vec<u8> {
    let mut body = if d.below(2) == 0 { b"AIFF".to_vec() } else { b"AIFC".to_vec() };
    let mut chunks: Vec<(&[u8], Vec<u8>)> = vec![(b"COMM", vec![0; 18]), (b"SSND", sound(d))];
    for _ in 0..d.below(4) {
        match d.below(4) {
            0 => chunks.push((b"NAME", word(d).as_bytes().to_vec())),
            1 => chunks.push((b"AUTH", word(d).as_bytes().to_vec())),
            2 => chunks.push((b"ANNO", word(d).as_bytes().to_vec())),
            _ => chunks.push((if d.below(2) == 0 { b"ID3 " } else { b"id3 " }, id3v2(d))),
        }
    }
    for (id, c) in chunks {
        body.extend_from_slice(id);
        be32(&mut body, c.len() as u32);
        body.extend(&c);
        if c.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut v = b"FORM".to_vec();
    be32(&mut v, body.len() as u32);
    v.extend(body);
    v
}

fn caf(d: &mut Dice) -> Vec<u8> {
    let mut v = b"caff".to_vec();
    v.extend_from_slice(&[0, 1, 0, 0]);
    let chunk = |v: &mut Vec<u8>, id: &[u8], c: &[u8], size: i64| {
        v.extend_from_slice(id);
        v.extend_from_slice(&size.to_be_bytes());
        v.extend_from_slice(c);
    };
    chunk(&mut v, b"desc", &[0; 32], 32);
    let mut info = Vec::new();
    let keys = ["title", "artist", "album", "genre", "comments", "track number", "year", "recorded date", "encoder"];
    let n = d.below(6);
    be32(&mut info, n as u32);
    for _ in 0..n {
        let k = *d.pick(&keys);
        info.extend_from_slice(k.as_bytes());
        info.push(0);
        let value = match k {
            "track number" => *d.pick(&NUMBERS),
            "year" | "recorded date" => *d.pick(&DATES),
            _ => word(d),
        };
        info.extend_from_slice(value.as_bytes());
        info.push(0);
    }
    if d.below(2) == 0 {
        chunk(&mut v, b"info", &info, info.len() as i64);
    }
    let s = sound(d);
    chunk(&mut v, b"data", &s, if d.below(6) == 0 { -1 } else { s.len() as i64 });
    if d.below(2) == 0 {
        chunk(&mut v, b"info", &info, info.len() as i64);
    }
    v
}

fn mp4_box(kind: &[u8], body: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut v = Vec::new();
    if d.below(12) == 0 {
        be32(&mut v, 1);
        v.extend_from_slice(kind);
        v.extend_from_slice(&(body.len() as u64 + 16).to_be_bytes());
    } else {
        be32(&mut v, body.len() as u32 + 8);
        v.extend_from_slice(kind);
    }
    v.extend_from_slice(body);
    v
}

fn m4a(d: &mut Dice) -> Vec<u8> {
    let mut ilst = Vec::new();
    let items: &[&[u8]] = &[b"\xA9nam", b"\xA9ART", b"\xA9alb", b"aART", b"\xA9day", b"\xA9gen", b"gnre", b"\xA9cmt", b"trkn", b"disk", b"covr", b"\xA9too"];
    for _ in 0..d.below(10) {
        let kind = *d.pick(items);
        let value: Vec<u8> = match kind {
            b"gnre" => vec![0, [0u8, 1, 17, 80, 81, 255][d.below(6) as usize]],
            b"trkn" | b"disk" => vec![0, 0, 0, d.below(30) as u8, 0, 12, 0, 0][..[8, 4, 3][d.below(3) as usize]].to_vec(),
            b"covr" => picture(d),
            b"\xA9day" => d.pick(&DATES).as_bytes().to_vec(),
            _ => word(d).as_bytes().to_vec(),
        };
        let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
        data.extend(value);
        if d.below(15) == 0 {
            data.truncate(5);
        }
        let inner = mp4_box(b"data", &data, d);
        ilst.extend(mp4_box(kind, &inner, d));
    }
    let mut meta = vec![0, 0, 0, 0];
    meta.extend(mp4_box(b"hdlr", &[0; 25], d));
    meta.extend(mp4_box(b"ilst", &ilst, d));
    let udta = mp4_box(b"meta", &meta, d);
    let mut moov = mp4_box(b"mvhd", &[0; 100], d);
    moov.extend(mp4_box(b"udta", &udta, d));
    let moov = mp4_box(b"moov", &moov, d);
    let mut v = mp4_box(b"ftyp", b"M4A \0\0\0\0isomM4A ", d);
    let mdat = mp4_box(b"mdat", &sound(d), d);
    if d.below(2) == 0 {
        v.extend(moov);
        v.extend(mdat);
    } else {
        v.extend(mdat);
        v.extend(moov);
    }
    v
}

/// A song of one kind or another.
fn song(d: &mut Dice) -> Vec<u8> {
    match d.below(8) {
        0 | 1 => {
            let mut v = id3v2(d);
            if d.below(6) == 0 {
                v.extend(flac_blocks(d));
            } else {
                v.extend(sound(d));
            }
            if d.below(3) == 0 {
                v.extend(id3v1(d));
            }
            v
        }
        2 => {
            let mut v = sound(d);
            v.extend(id3v1(d));
            v
        }
        3 => flac_blocks(d),
        4 => ogg_song(d),
        5 => wav(d),
        6 => aiff(d),
        _ => {
            if d.below(2) == 0 {
                caf(d)
            } else {
                m4a(d)
            }
        }
    }
}

/// Bytes damaged at random: changed, put in, taken out, cut short.
fn damaged(b: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut v = b.to_vec();
    for _ in 0..1 + d.below(4) {
        let at = d.below(v.len() as u64 + 1) as usize;
        match d.below(5) {
            0 | 1 if at < v.len() => v[at] = d.next() as u8,
            2 if at < v.len() => {
                v.remove(at);
            }
            3 => v.truncate(at),
            _ => v.insert(at, d.next() as u8),
        }
    }
    v
}

/// The test libraries' songs and photos on this computer (they're the person's test data and
/// aren't in the repository), at most so many of each.
fn found(endings: &[&str], most: usize) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Some(home) = std::env::var_os("HOME") else { return out };
    let mut stack = vec![Path::new(&home).join(".cache/theos-test")];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if out.len() >= most {
                return out;
            }
            if p.is_dir() {
                // (Not the files kept for the films' and songs' check, which are made to be
                // wrong in every way and aren't anybody's library.)
                if !matches!(p.file_name().and_then(|n| n.to_str()), Some("films" | "songs" | "streams")) {
                    stack.push(p);
                }
            } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.contains(&e.to_ascii_lowercase().as_str())) && p.metadata().is_ok_and(|m| m.len() < 64 << 20) {
                out.push(p);
            }
        }
    }
    out
}

// ---- photos made ----------------------------------------------------------------------------

/// A TIFF structure as cameras write their EXIF: its first directory with the way up and a
/// date, and the EXIF directory with the date it was taken.
fn exif_tiff(d: &mut Dice) -> Vec<u8> {
    let le = d.below(2) == 0;
    let u16b = |x: u16| if le { x.to_le_bytes() } else { x.to_be_bytes() };
    let u32b = |x: u32| if le { x.to_le_bytes() } else { x.to_be_bytes() };
    let dates = ["2024:05:17 10:11:12\0", "1969:12:31 23:59:59\0", "2199:12:31 00:00:00\0", "2200:01:01 00:00:00\0", "2023:13:01 00:00:00\0", "2023:00:10 00:00:00\0", "2021:06:32 00:00:00\0", "20 4:05:17 10:11:12\0", "+2024:+5:17 10:11:1\0", "2024:05:17\0", "2024:05\0\0\0\0\0\0\0\0\0\0\0\0", "\u{e9}024:05:17 10:11:12"];
    let mut t: Vec<u8> = if le { b"II".to_vec() } else { b"MM".to_vec() };
    t.extend_from_slice(&u16b(42));
    t.extend_from_slice(&u32b(8));
    // IFD0: orientation, DateTime, the EXIF directory's place.
    let date0 = d.pick(&dates).as_bytes().to_vec();
    let date1 = d.pick(&dates).as_bytes().to_vec();
    let mut entries: Vec<(u16, u16, u32, u32)> = Vec::new();
    if d.below(4) != 0 {
        entries.push((0x0112, 3, 1, [1, 2, 3, 6, 8, 0, 9, 65535][d.below(8) as usize]));
    }
    let n0 = 3usize;
    let ifd0_end = 8 + 2 + n0 * 12 + 4;
    let date0_at = ifd0_end as u32;
    let exif_at = date0_at + date0.len() as u32;
    let date1_at = exif_at + 2 + 12 + 4;
    if d.below(5) != 0 {
        entries.push((0x0132, 2, 20, date0_at));
    }
    if d.below(5) != 0 {
        entries.push((0x8769, 4, 1, exif_at));
    }
    while entries.len() < n0 {
        entries.push((0x010F, 2, 4, 0x4f4b4f));
    }
    if d.below(2) == 0 {
        entries.reverse();
    }
    t.extend_from_slice(&u16b(entries.len() as u16));
    for (tag, kind, count, value) in entries {
        t.extend_from_slice(&u16b(tag));
        t.extend_from_slice(&u16b(kind));
        t.extend_from_slice(&u32b(count));
        if kind == 3 {
            t.extend_from_slice(&u16b(value as u16));
            t.extend_from_slice(&[0, 0]);
        } else {
            t.extend_from_slice(&u32b(value));
        }
    }
    t.extend_from_slice(&u32b(0));
    t.extend(&date0);
    // The EXIF directory.
    t.extend_from_slice(&u16b(1));
    t.extend_from_slice(&u16b(if d.below(5) == 0 { 0x9004 } else { 0x9003 }));
    t.extend_from_slice(&u16b(2));
    t.extend_from_slice(&u32b(20));
    t.extend_from_slice(&u32b(date1_at));
    t.extend_from_slice(&u32b(0));
    t.extend(&date1);
    t
}

fn jpeg(d: &mut Dice) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8];
    if d.below(2) == 0 {
        v.extend_from_slice(&[0xFF, 0xE0, 0, 16]);
        v.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    }
    for _ in 0..d.below(3) {
        v.push(0xFF);
    }
    if d.below(6) != 0 {
        let t = exif_tiff(d);
        v.extend_from_slice(&[0xFF, 0xE1]);
        let len = t.len() + 8;
        v.extend_from_slice(&(len as u16).to_be_bytes());
        v.extend_from_slice(if d.below(10) == 0 { b"Exif\0\x01" } else { b"Exif\0\0" });
        v.extend(t);
    }
    v.extend_from_slice(&[0xFF, 0xDB, 0, 67]);
    v.extend(std::iter::repeat_n(1, 65));
    v.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0]);
    v.extend((0..d.below(2000)).map(|i| (i % 200) as u8));
    v.extend_from_slice(&[0xFF, 0xD9]);
    v
}

// ---- the checks -----------------------------------------------------------------------------

/// What a panic said, without its numbers (so that alike ones count together).
fn panic_kind(p: &Box<dyn std::any::Any + Send>) -> String {
    let s = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default();
    let mut out = String::new();
    for c in s.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    let at = WHERE.with(|w| w.borrow().clone());
    // (The reference's function it was in.)
    let source = include_str!("reference/tags.rs");
    let line: usize = at.rsplit(':').nth(1).and_then(|l| l.parse().ok()).unwrap_or(0);
    let function = source.lines().take(line).filter_map(|l| l.strip_prefix("fn ").or_else(|| l.strip_prefix("pub fn "))).last().and_then(|l| l.split('(').next()).unwrap_or("?");
    format!("{} (in `{}`)", out, function)
}

thread_local! {
    /// Where the last panic was (file:line:column).
    static WHERE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn quiet_hook() -> Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send> {
    Box::new(|info| {
        let at = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        // (`TAGS_LOUD=1`: every stop said as it happens, for finding one that isn't the
        // reference's and so ends the check.)
        if std::env::var_os("TAGS_LOUD").is_some() {
            eprintln!("stopped at {}: {}", at, info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default());
        }
        WHERE.with(|w| *w.borrow_mut() = at);
    })
}

pub fn exact(score: &mut Score, folder: &Path) {
    let Some(code) = part(score, folder, "tags") else { return };
    let mut kept = Kept::default();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(quiet_hook());

    // Songs: made, the test libraries', each damaged, and read with reads failing.
    let mut d = Dice(0x7a95_51d3);
    let mut songs: Vec<(String, Vec<u8>)> = (0..1500).map(|k| (format!("made song {}", k), song(&mut d))).collect();
    for p in found(&["mp3", "flac", "ogg", "opus", "oga", "m4a", "mp4", "wav", "aif", "aiff", "caf"], 200) {
        if let Ok(b) = std::fs::read(&p) {
            songs.push((p.display().to_string(), b));
        }
    }
    let real = songs.len() - 1500;
    // (`TAGS_PROFILE=1`: only the test libraries' songs, read forty times over by the part,
    // for a profiler; it says how many askings each kind of file took.)
    if std::env::var_os("TAGS_PROFILE").is_some() {
        let mut rounds: std::collections::BTreeMap<String, (usize, usize, usize)> = std::collections::BTreeMap::new();
        let t = std::time::Instant::now();
        for turn in 0..40 {
            for (name, b) in &songs[1500..] {
                if let Ok((_, n)) = drive(&code, &mut kept, "song_tags", "Reading", b.len() as u64, &mut reader(b)) {
                    if turn == 0 {
                        let kind = name.rsplit('.').next().unwrap_or("").to_lowercase();
                        let e = rounds.entry(kind).or_insert((0, 0, 0));
                        *e = (e.0 + 1, e.1 + n, e.2.max(n));
                    }
                }
            }
        }
        println!("      {} songs read forty times in {:.0} ms", real, t.elapsed().as_secs_f64() * 1000.0);
        for (kind, (files, askings, most)) in rounds {
            println!("      {}: {} files, {} askings ({} at the most)", kind, files, askings, most);
        }
        std::panic::set_hook(quiet);
        return;
    }
    let mut wrong = Vec::new();
    let mut why: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let (mut tried, mut rust_panics, mut both_stopped, mut rounds_most, mut with_tags) = (0, 0, 0, 0, 0);
    // (Each read as the k-th of all of them: the songs, then each one's four damaged copies,
    // made only as they're read, so that only one is held at a time.)
    let mut one = |k: usize, name: &str, b: &[u8]| {
        for failing in [false, true] {
            if failing && k % 3 != 0 {
                continue;
            }
            tried += 1;
            let size = b.len() as u64;
            let rust = std::panic::catch_unwind(|| {
                if failing {
                    rt::read(&mut flaky(b, k as u64), size)
                } else {
                    rt::read(&mut reader(b), size)
                }
            });
            let bravo = if failing { drive(&code, &mut kept, "song_tags", "Reading", size, &mut flaky(b, k as u64)) } else { drive(&code, &mut kept, "song_tags", "Reading", size, &mut reader(b)) };
            match (rust, bravo) {
                (Ok(t), Ok((v, rounds))) => {
                    rounds_most = rounds_most.max(rounds);
                    let r = rust_said(&t);
                    if t.title.is_some() || t.artist.is_some() || t.cover.is_some() {
                        with_tags += 1;
                    }
                    same(&mut wrong, &format!("{} ({} bytes{})", name, b.len(), if failing { ", some reads failing" } else { "" }), r, bravo_said(&code, &v));
                }
                (Ok(t), Err(e)) => same(&mut wrong, &format!("{} ({} bytes)", name, b.len()), rust_said(&t), format!("stopped: {}", e)),
                (Err(p), Ok(_)) => {
                    rust_panics += 1;
                    *why.entry(panic_kind(&p)).or_insert(0) += 1;
                }
                (Err(p), Err(_)) => {
                    rust_panics += 1;
                    both_stopped += 1;
                    *why.entry(panic_kind(&p)).or_insert(0) += 1;
                }
            }
        }
    };
    for (k, (name, b)) in songs.iter().enumerate() {
        one(k, name, b);
    }
    let mut k = songs.len();
    for (name, b) in &songs {
        for j in 0..4 {
            let v = damaged(b, &mut d);
            one(k, &format!("{} damaged ({})", name, j), &v);
            k += 1;
        }
    }
    // How long the test libraries' songs take to read, each way (from memory; the quickest of
    // three).
    if real > 0 {
        let real_songs = &songs[1500..];
        let best = |f: &mut dyn FnMut()| {
            (0..3)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min)
        };
        // (A song the Rust stops on, a damaged one kept among the test files, is passed
        // over: until 30 December 2026 one ended the whole check here, without a word.)
        let r = best(&mut || real_songs.iter().for_each(|(_, b)| drop(std::panic::catch_unwind(|| rt::read(&mut reader(b), b.len() as u64)))));
        let g = best(&mut || real_songs.iter().for_each(|(_, b)| drop(drive(&code, &mut kept, "song_tags", "Reading", b.len() as u64, &mut reader(b)))));
        println!("      the test libraries' {} songs read: Rust {:.2} ms, Bravo {:.2} ms", real, r, g);
    }
    std::panic::set_hook(quiet);
    // (What the Rust stopped on: in the kernel, a crash.)
    for (k, n) in &why {
        println!("      the Rust stopped {} times: {}", n, k);
    }
    score.check(
        &format!(
            "parts: songs' tags in Bravo are read as Rust read them ({} readings: 1,500 songs made of every kind and {} from the test libraries, each damaged 4 times, a third read again with reads failing; {} with tags; at most {} pieces asked for; the Rust stopped on {} of them, Bravo too on {})",
            tried, real, with_tags, rounds_most, rust_panics, both_stopped
        ),
        wrong.is_empty(),
        || wrong.join("\n"),
    );

    // Photos: made with EXIF, the test libraries' JPEGs, each damaged.
    let quiet = std::panic::take_hook();
    std::panic::set_hook(quiet_hook());
    let mut photos: Vec<(String, Vec<u8>)> = (0..2000).map(|k| (format!("made photo {}", k), jpeg(&mut d))).collect();
    for p in found(&["jpg", "jpeg"], 150) {
        if let Ok(b) = std::fs::read(&p) {
            photos.push((p.display().to_string(), b));
        }
    }
    let real_photos = photos.len() - 2000;
    let mut wrong = Vec::new();
    let (mut dated, mut turned, mut tiffs, mut panics) = (0, 0, 0, 0);
    // (Likewise each damaged copy made only as it's read.)
    let mut one = |name: &str, b: &[u8]| {
        let size = b.len() as u64;
        let seen = |v: &Value, what: &str| whole_of(get(v, field(&code, "Seen", what)));
        // When it was taken.
        let rust = std::panic::catch_unwind(|| rt::exif_date(b));
        match (rust, drive(&code, &mut kept, "photo_date", "Seen", size, &mut reader(b))) {
            (Ok(date), Ok((v, _))) => {
                dated += date.is_some() as usize;
                let r = date.map_or(String::from("no date"), |(y, m, d)| format!("{}-{}-{}", y, m, d));
                let g = if seen(&v, "year") == 0 { String::from("no date") } else { format!("{}-{}-{}", seen(&v, "year"), seen(&v, "month"), seen(&v, "day")) };
                same(&mut wrong, &format!("when {} was taken", name), r, g);
            }
            (Ok(_), Err(e)) => same(&mut wrong, &format!("when {} was taken", name), String::from("a date"), e),
            (Err(_), _) => panics += 1,
        }
        // Which way up.
        let rust = std::panic::catch_unwind(|| rt::jpeg_orientation(b));
        match (rust, drive(&code, &mut kept, "photo_turn", "Seen", size, &mut reader(b))) {
            (Ok(o), Ok((v, _))) => {
                turned += (o != 1) as usize;
                same(&mut wrong, &format!("which way up {} goes", name), o.to_string(), seen(&v, "turn").to_string());
            }
            (Ok(_), Err(e)) => same(&mut wrong, &format!("which way up {} goes", name), String::from("a way up"), e),
            (Err(_), _) => panics += 1,
        }
        // The EXIF's TIFF structure on its own, as a WebP's or a camera raw file's.
        if let Some(at) = b.windows(6).position(|w| w == b"Exif\0\0") {
            let t = &b[at + 6..];
            tiffs += 1;
            let rust = std::panic::catch_unwind(|| rt::tiff_orientation(t));
            match (rust, drive(&code, &mut kept, "tiff_turn", "Seen", t.len() as u64, &mut reader(t))) {
                (Ok(o), Ok((v, _))) => same(&mut wrong, &format!("the TIFF in {}", name), o.map_or(0, |x| x as i64).to_string(), seen(&v, "turn").to_string()),
                (Ok(_), Err(e)) => same(&mut wrong, &format!("the TIFF in {}", name), String::from("a way up"), e),
                (Err(_), _) => panics += 1,
            }
        }
    };
    for (name, b) in &photos {
        one(name, b);
    }
    for (name, b) in &photos {
        for k in 0..3 {
            let mut v = damaged(&b[..b.len().min(4096)], &mut d);
            v.extend_from_slice(&b[b.len().min(4096)..]);
            one(&format!("{} damaged ({})", name, k), &v);
        }
    }
    let all_photos = photos.len() * 4;
    std::panic::set_hook(quiet);
    score.check(
        &format!(
            "parts: photos' EXIF in Bravo is read as Rust read it ({} JPEGs: 2,000 made and {} from the test libraries, each damaged 3 times; {} with a date, {} turned, {} TIFF structures on their own; the Rust stopped {} times)",
            all_photos,
            real_photos,
            dated,
            turned,
            tiffs,
            panics
        ),
        wrong.is_empty(),
        || wrong.join("\n"),
    );
}
