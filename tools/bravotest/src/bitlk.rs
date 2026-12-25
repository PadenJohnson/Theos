//! BitLocker: the kernel's part in Bravo (`src/parts/bitlocker.bravo`, asked through
//! `src/fs/bitlocker.rs`) held to the Rust that read locked volumes until 25 December 2026
//! (`reference/bitlocker.rs`). First its pieces by themselves: a recovery key's digits, a
//! password's letters, keys opened (and not opened) by AES-CCM, startup key files, the
//! stretching. Then whole volumes made up here, of every kind there is (the six ways of
//! locking, sectors of 512 and 4096 bytes, BitLocker To Go, a clear key or a key file, first
//! sectors kept anywhere), as they are and damaged: what each says of itself, what opens it,
//! and its bytes read from anywhere. Then the volumes Windows made (cryptsetup's test set,
//! where this computer has it): opened each way and read whole.

use crate::fs_new::bitlocker as new;
use crate::fs_old::bitlocker as old;
use crate::fsshim::{BlockDev, FsError};
use crate::host_parts::{ask_values, Value};
use crate::six::Dice;
use crate::Score;
use bravotest::math::aes::Aes;
use bravotest::math::check::{crc32, sha256};

/// A drive that's bytes in memory, with blocks of a size.
struct Disk<'a> {
    data: &'a [u8],
    block: usize,
}

impl BlockDev for Disk<'_> {
    fn block_size(&self) -> usize {
        self.block
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let at = (lba as usize).checked_mul(self.block).ok_or(FsError::Io)?;
        let src = at.checked_add(buf.len()).and_then(|end| self.data.get(at..end)).ok_or(FsError::Io)?;
        buf.copy_from_slice(src);
        Ok(())
    }
}

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

fn text(t: &str) -> Value {
    Value::Text(crate::host_parts::Counted::new(String::from(t)))
}

/// AES-CCM as BitLocker locks a key with it: what's locked, and the tag.
fn ccm_sealed(key: &[u8], nonce: &[u8; 12], plain: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let aes = Aes::new(key);
    let enc = |mut b: [u8; 16]| {
        aes.encrypt(&mut b);
        b
    };
    let counter = |i: u32| {
        let mut a = [0u8; 16];
        a[0] = 2;
        a[1..13].copy_from_slice(nonce);
        a[13..16].copy_from_slice(&i.to_be_bytes()[1..]);
        enc(a)
    };
    let mut b0 = [0u8; 16];
    b0[0] = 0x3A;
    b0[1..13].copy_from_slice(nonce);
    b0[13..16].copy_from_slice(&(plain.len() as u32).to_be_bytes()[1..]);
    let mut x = enc(b0);
    for chunk in plain.chunks(16) {
        for (a, b) in x.iter_mut().zip(chunk) {
            *a ^= b;
        }
        x = enc(x);
    }
    let s0 = counter(0);
    let tag: [u8; 16] = core::array::from_fn(|i| x[i] ^ s0[i]);
    let mut out = plain.to_vec();
    for (j, chunk) in out.chunks_mut(16).enumerate() {
        let s = counter(j as u32 + 1);
        for (x, k) in chunk.iter_mut().zip(s.iter()) {
            *x ^= k;
        }
    }
    (out, tag)
}

/// A key as the metadata keeps one: [size, twelve bytes, the key].
fn key_entry(key: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut out = ((12 + key.len()) as u16).to_le_bytes().to_vec();
    out.extend((0..10).map(|_| d.next() as u8));
    out.extend(key);
    out
}

fn random(n: usize, d: &mut Dice) -> Vec<u8> {
    (0..n).map(|_| d.next() as u8).collect()
}

// ---- the pieces --------------------------------------------------------------------------------

fn pieces() -> Result<usize, String> {
    let mut d = Dice(0xb17_10c);
    let mut n = 0;
    // A recovery key as it's typed.
    let good = "042647-302313-590458-071500-554323-116567-412181-516978";
    for k in 0..3000 {
        let t: String = match k % 6 {
            0 => String::from(good),
            1 => crate::six::damaged(good, &mut d),
            2 => good.replace('-', [" ", "", "--", " - "][d.below(4) as usize]),
            3 => (0..8).map(|_| format!("{:06}", d.below(65536 + 3) * 11)).collect::<Vec<_>>().join("-"),
            4 => (0..d.below(60)).map(|_| *d.pick(&['0', '1', '5', '9', '-', ' ', 'a', '\u{e9}', '\n'])).collect(),
            _ => (0..8).map(|_| format!("{:06}", d.below(1_000_000))).collect::<Vec<_>>().join("-"),
        };
        let was = old::recovery_bytes(&t).map_or(Vec::new(), |r| r.to_vec());
        let is = ask_values("bitlocker", "recovery_bytes", vec![text(&t)]).ok_or("recovery_bytes couldn't be asked")?;
        if was != is.bytes() {
            return Err(format!("the recovery key {:?}: {:?} by the Rust, {:?} by Bravo", t, was, is.bytes()));
        }
        n += 1;
    }
    // A password's letters as Windows hashes them.
    for k in 0..600 {
        let t: String = (0..d.below(20)).map(|_| *d.pick(&['a', 'Z', '0', ' ', '\u{e9}', '\u{20ac}', '\u{65e5}', '\u{1f600}', '\u{10000}', '\u{7ff}', '\u{800}', '\u{ffff}', '\u{7f}', '\u{80}'])).collect();
        let was: Vec<u8> = t.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let is = ask_values("bitlocker", "utf16_low", vec![text(&t)]).ok_or("utf16_low couldn't be asked")?;
        if was != is.bytes() {
            return Err(format!("the password {:?} ({}): {:?} by the Rust, {:?} by Bravo", t, k, was, is.bytes()));
        }
        n += 1;
    }
    // Numbers as Windows writes them.
    for _ in 0..300 {
        let g: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
        let is = ask_values("bitlocker", "guid_text", vec![bytes(&g)]).ok_or("guid_text couldn't be asked")?;
        let short = ask_values("bitlocker", "short_id", vec![bytes(&g)]).ok_or("short_id couldn't be asked")?;
        if old::guid_text(&g) != is.text() || old::short_id(&g) != short.text() {
            return Err(format!("the number {:?}: {} {} by the Rust, {} {} by Bravo", g, old::guid_text(&g), old::short_id(&g), is.text(), short.text()));
        }
        n += 1;
    }
    // Keys locked with AES-CCM: as they are, and damaged.
    for k in 0..2500 {
        let key = random(*d.pick(&[16, 32, 32, 16, 24, 8, 0, 33]), &mut d);
        let nonce: [u8; 12] = core::array::from_fn(|_| d.next() as u8);
        let inside = match d.below(6) {
            0 => random(d.below(90) as usize, &mut d),
            _ => {
                let key = random(*d.pick(&[16, 32, 48, 64, 15, 20]), &mut d);
                key_entry(&key, &mut d)
            }
        };
        let (mut locked, mut tag) = ccm_sealed(&key, &nonce, &inside);
        let mut nonce = nonce.to_vec();
        match d.below(8) {
            0 if !locked.is_empty() => {
                let at = d.below(locked.len() as u64) as usize;
                locked[at] ^= 1 << d.below(8);
            }
            1 => tag[d.below(16) as usize] ^= 1 << d.below(8),
            2 => nonce[d.below(12) as usize] ^= 1,
            3 => locked.truncate(d.below(locked.len() as u64 + 1) as usize),
            4 => nonce.truncate(d.below(12) as usize),
            _ => {}
        }
        let was = old::ccm_open(&key, &nonce, &tag, &locked).and_then(|p| old::key_data(&p)).unwrap_or_default();
        let is = ask_values("bitlocker", "key_opened", vec![bytes(&key), bytes(&nonce), bytes(&tag), bytes(&locked)]).ok_or("key_opened couldn't be asked")?;
        if was != is.bytes() {
            return Err(format!("a key locked by CCM ({}; a key of {} bytes, {} locked): {:?} by the Rust, {:?} by Bravo", k, key.len(), locked.len(), was, is.bytes()));
        }
        n += 1;
    }
    // Startup key files.
    for k in 0..2000 {
        let guid: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
        let mut f = key_file(&guid, &random(32, &mut d), &mut d);
        for _ in 0..d.below(3) {
            match d.below(4) {
                0 => f.truncate(d.below(f.len() as u64 + 1) as usize),
                1 if !f.is_empty() => {
                    let at = d.below(f.len() as u64) as usize;
                    f[at] = d.next() as u8;
                }
                2 if f.len() > 60 => {
                    let at = (*d.pick(&[0usize, 4, 16, 50, 52, 80, 84])).min(f.len() - 1);
                    f[at] ^= 1 << d.below(8);
                }
                _ => {}
            }
        }
        let was = old::startup_key(&f, &guid).unwrap_or_default();
        let is = ask_values("bitlocker", "startup_key", vec![bytes(&f), bytes(&guid)]).ok_or("startup_key couldn't be asked")?;
        if was != is.bytes() {
            return Err(format!("a startup key file ({}, {} bytes): {:?} by the Rust, {:?} by Bravo", k, f.len(), was, is.bytes()));
        }
        n += 1;
    }
    // The stretching, once (a million rounds).
    let initial: [u8; 32] = core::array::from_fn(|_| d.next() as u8);
    let salt: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
    let is = ask_values("bitlocker", "stretched", vec![bytes(&initial), bytes(&salt)]).ok_or("stretched couldn't be asked")?;
    if old::stretch(&initial, &salt)[..] != *is.bytes() {
        return Err(String::from("a key stretched isn't the Rust's"));
    }
    Ok(n + 1)
}

/// A startup key file (.BEK) for a protector, with this key in it.
fn key_file(guid: &[u8; 16], key: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut f = vec![0u8; 80];
    f[4..8].copy_from_slice(&1u32.to_le_bytes());
    f[16..32].copy_from_slice(guid);
    f[50..52].copy_from_slice(&6u16.to_le_bytes());
    f[52..54].copy_from_slice(&9u16.to_le_bytes());
    // (Something else first, now and then, or a key of no bytes; then the key.)
    if d.below(3) == 0 {
        let n = 8 + d.below(20) as usize;
        let mut e = vec![0u8; n];
        e[0..2].copy_from_slice(&(n as u16).to_le_bytes());
        e[4..6].copy_from_slice(&7u16.to_le_bytes());
        f.extend(e);
    }
    if d.below(4) == 0 {
        let mut e = vec![0u8; 12];
        e[0..2].copy_from_slice(&12u16.to_le_bytes());
        e[4..6].copy_from_slice(&1u16.to_le_bytes());
        f.extend(e);
    }
    let mut e = vec![0u8; 12];
    e[0..2].copy_from_slice(&((12 + key.len()) as u16).to_le_bytes());
    e[4..6].copy_from_slice(&1u16.to_le_bytes());
    e.extend(key);
    f.extend(e);
    let long = f.len() as u32;
    f[0..4].copy_from_slice(&long.to_le_bytes());
    f
}

// ---- volumes made up ---------------------------------------------------------------------------

/// A made-up volume: its bytes, how long the drive's blocks are, and its key file if it's
/// opened by one.
struct Made {
    image: Vec<u8>,
    block: usize,
    key_file: Option<Vec<u8>>,
    what: String,
}

fn entry(kind: u16, value: u16, body: &[u8]) -> Vec<u8> {
    let mut e = ((8 + body.len()) as u16).to_le_bytes().to_vec();
    e.extend(kind.to_le_bytes());
    e.extend(value.to_le_bytes());
    e.extend(1u16.to_le_bytes());
    e.extend(body);
    e
}

fn made_up(d: &mut Dice) -> Made {
    let sector = *d.pick(&[512usize, 512, 4096]);
    let block = if sector == 4096 && d.below(2) == 0 { 4096 } else { 512 };
    let method = 0x8000 + d.below(6) as u16;
    let to_go = d.below(5) == 0;
    // Where things are: three copies of the metadata, and the first sectors, each in a
    // stretch of 64 KB of its own.
    let stretches = 7 + d.below(6) as usize;
    let size = stretches * 65536 + sector * d.below(40) as usize;
    let size = size.div_ceil(4096) * 4096;
    let mut image = random(size, d);
    let mut places: Vec<usize> = Vec::new();
    while places.len() < 4 {
        let p = 65536 * (1 + d.below(stretches as u64 - 1) as usize);
        if !places.contains(&p) {
            places.push(p);
        }
    }
    let header_sectors = 1 + d.below(16) as usize;
    // The keys.
    let fvek = random(*d.pick(&[64, 64, 32, 48, 16]), d);
    let vmk = random(32, d);
    let clear = random(32, d);
    let file_key = random(32, d);
    let guid: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
    let opened_by = d.below(4);
    let mut entries = Vec::new();
    let protector = |kind: u16, under: Option<&[u8]>, open: Option<&[u8]>, d: &mut Dice| {
        let mut body = guid.to_vec();
        body.extend([0u8; 10]);
        body.extend(kind.to_le_bytes());
        if d.below(3) == 0 {
            let mut salt = vec![0u8; 4];
            salt.extend(random(16, d));
            body.extend(entry(0, 3, &salt));
        }
        if let Some(open) = open {
            let mut b = vec![0u8; 4];
            b.extend(open);
            body.extend(entry(0, 1, &b));
        }
        // (Now and then things too short to be what they say: a clear key of no bytes, a
        // locked key without room for its nonce and tag, a salt cut off.)
        match d.below(10) {
            0 => body.extend(entry(0, 1, &[0; 4])),
            1 => body.extend(entry(0, 5, &random(12 + d.below(16) as usize, d))),
            2 => body.extend(entry(0, 3, &random(d.below(20) as usize, d))),
            _ => {}
        }
        if let Some(under) = under {
            let nonce: [u8; 12] = core::array::from_fn(|_| d.next() as u8);
            let (locked, tag) = ccm_sealed(under, &nonce, &key_entry(&vmk, d));
            let mut b = nonce.to_vec();
            b.extend(tag);
            b.extend(locked);
            body.extend(entry(0, 5, &b));
        }
        entry(2, 8, &body)
    };
    // (Something too short to be a protector; one that needs a password, which nobody types
    // here; then what opens it.)
    if d.below(5) == 0 {
        entries.extend(entry(2, 8, &random(d.below(28) as usize, d)));
    }
    if d.below(2) == 0 {
        entries.extend(protector(*d.pick(&[0x2000u16, 0x0800, 0x0100, 0x1000, 0x0500, 0x7777]), Some(&random(32, d)), None, d));
    }
    // (A key file's protector before the clear key's, now and then: the clear key is still
    // what's tried first.)
    let file_first = opened_by < 2 && d.below(4) == 0;
    if file_first {
        entries.extend(protector(0x0200, Some(&file_key), None, d));
    }
    match opened_by {
        0 | 1 => entries.extend(protector(0, Some(&clear), Some(&clear), d)),
        2 => entries.extend(protector(0x0200, Some(&file_key), None, d)),
        _ => {}
    }
    if d.below(4) == 0 {
        entries.extend(protector(0x0200, Some(&file_key), None, d));
    }
    // (A clear key that's said to be there and isn't.)
    if opened_by >= 2 && d.below(4) == 0 {
        let mut body = guid.to_vec();
        body.extend([0u8; 12]);
        body.extend(entry(0, 1, &[0; 4]));
        entries.extend(entry(2, 8, &body));
    }
    let nonce: [u8; 12] = core::array::from_fn(|_| d.next() as u8);
    let (locked, tag) = ccm_sealed(&vmk, &nonce, &key_entry(&fvek, d));
    let mut b = nonce.to_vec();
    b.extend(tag);
    b.extend(locked);
    entries.extend(entry(3, 5, &b));
    // (A second volume key, which isn't the one.)
    if d.below(5) == 0 {
        entries.extend(entry(3, 5, &random(28 + d.below(40) as usize, d)));
    }
    for _ in 0..[0, 1, 1, 1, 2][d.below(5) as usize] {
        let name = *d.pick(&["DESKTOP-1AB2C3D C: 04/12/2026", "Caf\u{e9} \u{1f600} E:", "", "x", "Second"]);
        let mut b: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        b.extend([0, 0]);
        if d.below(3) == 0 {
            b.extend([0x41, 0, 0x3d, 0xd8]);
        }
        entries.extend(entry(7, 2, &b));
    }
    let moved = d.below(3) != 0;
    // (Where the first sectors are kept: between two sectors, or two of the drive's blocks, on
    // a volume that's been damaged.)
    let kept_at = places[3] + [0usize, 0, 0, 0, 0, 100, 512][d.below(7) as usize];
    if moved {
        let mut b = (kept_at as u64).to_le_bytes().to_vec();
        b.extend(((header_sectors * sector) as u64).to_le_bytes());
        entries.extend(entry(0xF, 0xF, &b));
    }
    // What counts ends here; now and then there's more after it that doesn't: another name,
    // another place for the first sectors, a clear key.
    let counted = entries.len();
    if d.below(4) == 0 {
        match d.below(3) {
            0 => entries.extend(entry(7, 2, &"Later\0".encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>())),
            1 => {
                let mut b = (places[2] as u64).to_le_bytes().to_vec();
                b.extend((sector as u64).to_le_bytes());
                entries.extend(entry(0xF, 0xF, &b));
            }
            _ => entries.extend(protector(0, Some(&clear), Some(&clear), d)),
        }
    }
    // The metadata, three times.
    let real = (112 + entries.len()).div_ceil(16) * 16;
    let mut meta = vec![0u8; 65536];
    meta[0..8].copy_from_slice(b"-FVE-FS-");
    meta[8..10].copy_from_slice(&((real / 16) as u16).to_le_bytes());
    meta[10..12].copy_from_slice(&2u16.to_le_bytes());
    let state: u16 = if d.below(12) == 0 { 1 } else { 4 };
    meta[12..14].copy_from_slice(&state.to_le_bytes());
    meta[14..16].copy_from_slice(&4u16.to_le_bytes());
    meta[16..24].copy_from_slice(&(size as u64).to_le_bytes());
    meta[28..32].copy_from_slice(&(if moved { 0 } else { header_sectors } as u32).to_le_bytes());
    for k in 0..3 {
        meta[32 + 8 * k..40 + 8 * k].copy_from_slice(&(places[k] as u64).to_le_bytes());
    }
    meta[56..64].copy_from_slice(&(kept_at as u64).to_le_bytes());
    meta[64..68].copy_from_slice(&((48 + counted) as u32).to_le_bytes());
    meta[80..96].copy_from_slice(&random(16, d));
    meta[100..102].copy_from_slice(&(if d.below(15) == 0 { 0x8006 } else { method }).to_le_bytes());
    meta[112..112 + entries.len()].copy_from_slice(&entries);
    meta[real..real + 2].copy_from_slice(&8u16.to_le_bytes());
    meta[real + 2..real + 4].copy_from_slice(&1u16.to_le_bytes());
    let sum = crc32(&meta[..real]);
    meta[real + 4..real + 8].copy_from_slice(&sum.to_le_bytes());
    for (k, p) in places.iter().take(3).enumerate() {
        image[*p..*p + 65536].copy_from_slice(&meta);
        // (The first copy spoilt now and then: the next is read.)
        if k == 0 && d.below(5) == 0 {
            image[*p + 20] ^= 1;
        }
    }
    // The first sector.
    let first = block.max(512);
    image[..first].fill(0);
    let kind: [u8; 16] = match d.below(12) {
        0 => [0x3b, 0x4d, 0xa8, 0x92, 0x80, 0xdd, 0x0e, 0x4d, 0x9e, 0x4e, 0xb1, 0xe3, 0x28, 0x4e, 0xae, 0xd8],
        1 if !to_go => core::array::from_fn(|_| d.next() as u8),
        _ => [0x3b, 0xd6, 0x67, 0x49, 0x29, 0x2e, 0xd8, 0x4a, 0x83, 0x99, 0xf6, 0xa3, 0x39, 0xe3, 0xd0, 0x01],
    };
    let at = if to_go { 424 } else { 160 };
    image[3..11].copy_from_slice(if to_go { b"MSWIN4.1" } else { b"-FVE-FS-" });
    let said: u16 = if sector == 512 && d.below(2) == 0 { 0 } else { sector as u16 };
    image[11..13].copy_from_slice(&said.to_le_bytes());
    image[at..at + 16].copy_from_slice(&kind);
    for k in 0..3 {
        image[at + 16 + 8 * k..at + 24 + 8 * k].copy_from_slice(&(places[k] as u64).to_le_bytes());
    }
    let what = format!("method {:#x}, sectors of {}, blocks of {}{}, opened by {}", method, sector, block, if to_go { ", To Go" } else { "" }, ["a clear key", "a clear key", "a key file", "nothing here"][opened_by as usize]);
    Made { image, block, key_file: (opened_by == 2 || file_first || d.below(6) == 0).then(|| key_file(&guid, &file_key, d)), what }
}

/// A volume both ways: what it says of itself, what opens it, and its bytes from `reads`
/// places. How many things were the same, and the first that wasn't.
fn same_volume(image: &[u8], block: usize, secrets: &[(&str, Secret)], reads: usize, whole: Option<&mut Vec<u8>>, d: &mut Dice) -> Result<(usize, Option<String>), String> {
    let mut whole = whole;
    let (mut one, mut other) = (Disk { data: image, block }, Disk { data: image, block });
    let rust = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::listen(|| old::detect(&mut one, 0))));
    let Ok((was, said_was)) = rust else { return Err(String::from("looking at it")) };
    let (is, said_is) = crate::listen(|| new::detect(&mut other, 0));
    if said_was != said_is {
        return Ok((0, Some(format!("the log: Rust {:?}, Bravo {:?}", said_was, said_is))));
    }
    let (was, is) = match (was, is) {
        (None, None) => return Ok((1, None)),
        (Some(a), Some(b)) => (a, b),
        (a, b) => return Ok((0, Some(format!("found: {} by the Rust, {} by Bravo", a.is_some(), b.is_some())))),
    };
    let of_was = (was.description.clone(), was.id, was.unusual.map(String::from), was.needs().iter().map(|n| n.to_string()).collect::<Vec<_>>(), was.has_clear_key(), was.bek_names(), old::short_id(&was.id));
    let of_is = (is.description.clone(), is.id, is.unusual.clone(), is.needs(), is.has_clear_key(), is.bek_names(), is.short_id());
    if of_was != of_is {
        return Ok((1, Some(format!("what it says of itself: Rust {:?}, Bravo {:?}", of_was, of_is))));
    }
    let mut same = 2;
    for (name, secret) in secrets {
        let (a, b) = match secret {
            Secret::Typed(t) => (old::Secret::Typed(t), new::Secret::Typed(t)),
            Secret::File(f) => (old::Secret::File(f), new::Secret::File(f)),
            Secret::None => (old::Secret::None, new::Secret::None),
        };
        let Ok((ka, said_a)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::listen(|| was.unlock(a)))) else { return Err(String::from("unlocking it")) };
        let (kb, said_b) = crate::listen(|| is.unlock(b));
        if said_a != said_b {
            return Ok((same, Some(format!("the log, opened with {}: Rust {:?}, Bravo {:?}", name, said_a, said_b))));
        }
        let (ka, kb) = match (ka, kb) {
            (None, None) => {
                same += 1;
                continue;
            }
            (Some(a), Some(b)) => (a, b),
            (a, b) => return Ok((same, Some(format!("opened with {}: {} by the Rust, {} by Bravo", name, a.is_some(), b.is_some())))),
        };
        if ka.size != kb.size {
            return Ok((same, Some(format!("its length, opened with {}: Rust {}, Bravo {}", name, ka.size, kb.size))));
        }
        same += 1;
        let long = image.len() as u64;
        let mut places: Vec<(u64, usize)> = Vec::new();
        // (All of it, a megabyte at a time, the first time it opens: kept for whoever asked.)
        let all = whole.as_ref().is_some_and(|w| w.is_empty()) && !std::env::var("BITLK_WHOLE").is_ok_and(|w| w == "0");
        if all {
            let long = ka.size.min(long);
            places.extend((0..long.div_ceil(1 << 20)).map(|k| (k << 20, (long - (k << 20)).min(1 << 20) as usize)));
        }
        let megabytes = places.len();
        // Round where its first sectors stop being kept elsewhere, and round each copy of the
        // metadata (which reads as noughts): a sector that's half one thing and half another.
        let at = if image.get(3..11) == Some(b"MSWIN4.1") { 440 } else { 176 };
        let mut edges: Vec<u64> = (0..3).filter_map(|k| image.get(at + 8 * k..at + 8 * k + 8)).map(|b| u64::from_le_bytes(b.try_into().unwrap())).flat_map(|p| [p, p.wrapping_add(65536)]).collect();
        edges.extend((1..=16).flat_map(|h| [h * 512, h * 4096]));
        for edge in edges.into_iter().filter(|e| *e < long + 70_000) {
            if reads > 0 && d.below(if reads > 20 { 2 } else { 6 }) == 0 {
                let before = [0u64, 1, 300, 511, 512, 513, 4096, 5000][d.below(8) as usize];
                places.push((edge.saturating_sub(before), [1usize, 512, 513, 1024, 4096, 4097, 9000][d.below(7) as usize]));
            }
        }
        for _ in 0..reads {
            let at = match d.below(8) {
                0 => d.below(70_000),
                1 => long - d.below(9000).min(long),
                _ => d.below(long + 5000),
            };
            let n = match d.below(6) {
                0 => 1 + d.below(40) as usize,
                1 => 4096 * (1 + d.below(40) as usize),
                2 => 512,
                _ => 1 + d.below(70_000) as usize,
            };
            places.push((if d.below(3) == 0 { at / 512 * 512 } else { at }, n));
        }
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for (k, (at, n)) in places.into_iter().enumerate() {
            a.clear();
            a.resize(n, 0);
            b.clear();
            b.resize(n, 0);
            let Ok(ra) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ka.read(&mut one, 0, at, &mut a))) else { return Err(String::from("reading it")) };
            let rb = kb.read(&mut other, 0, at, &mut b);
            if ra != rb || (ra.is_ok() && a != b) {
                let first = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(0);
                return Ok((same, Some(format!("{} bytes from {}, opened with {}: Rust {:?}, Bravo {:?}, first different at {}", n, at, name, ra, rb, first))));
            }
            if let (true, Some(w)) = (all && k < megabytes, whole.as_mut()) {
                w.extend_from_slice(&b);
            }
            same += 1;
        }
    }
    Ok((same, None))
}

/// What a volume is tried with.
enum Secret {
    Typed(String),
    File(Vec<u8>),
    None,
}

fn made_volumes(rounds: usize) -> (usize, usize, usize, Vec<String>) {
    let mut d = Dice(0xf7e_f7e);
    let (mut volumes, mut same, mut stopped) = (0, 0, 0);
    let mut wrong = Vec::new();
    let first_only = std::env::var_os("BITLK_FIRST").is_some();
    for k in 0..rounds {
        let made = made_up(&mut d);
        let mut secrets = vec![("nothing", Secret::None)];
        // (Something typed that opens nothing: where a protector takes a password that's a
        // second or two of stretching each way, so for one volume in ten.)
        if k % 10 == 0 {
            secrets.push(("words that aren't its password", Secret::Typed(String::from("12345-12"))));
        }
        if let Some(f) = &made.key_file {
            secrets.push(("its key file", Secret::File(f.clone())));
            let mut spoilt = f.clone();
            let at = d.below(spoilt.len() as u64) as usize;
            spoilt[at] ^= 1 << d.below(8);
            secrets.push(("its key file, spoilt", Secret::File(spoilt)));
        }
        // As it is, then damaged: in its first sector, or in a copy of its metadata (whose sum
        // is put right as often as not, so that what's damaged is read).
        for round in 0..6 {
            if first_only && !wrong.is_empty() {
                break;
            }
            let mut image = made.image.clone();
            if round > 0 {
                let copies: Vec<usize> = (0..3).map(|k| u64::from_le_bytes(made.image[if &made.image[3..11] == b"MSWIN4.1" { 440 } else { 176 } + 8 * k..][..8].try_into().unwrap()) as usize).collect();
                for _ in 0..1 + d.below(3) {
                    if d.below(4) == 0 {
                        let at = *d.pick(&[3usize, 11, 12, 160, 170, 176, 184, 192, 424, 440, 448]) + d.below(8) as usize;
                        image[at] = if d.below(2) == 0 { image[at] ^ 1 << d.below(8) } else { d.next() as u8 };
                    } else {
                        let copy = copies[if d.below(3) == 0 { d.below(3) as usize } else { 0 }];
                        let real = (u16::from_le_bytes([image[copy + 8], image[copy + 9]]) as usize) << 4;
                        let at = copy + if d.below(3) == 0 { d.below(112) as usize } else { 112 + d.below(real.saturating_sub(112).max(1) as u64) as usize };
                        image[at] = if d.below(2) == 0 { image[at] ^ 1 << d.below(8) } else { d.next() as u8 };
                        if d.below(3) != 0 && real + 8 <= 65536 {
                            let sum = crc32(&image[copy..copy + real]);
                            image[copy + real + 4..copy + real + 8].copy_from_slice(&sum.to_le_bytes());
                        }
                    }
                }
            }
            volumes += 1;
            match same_volume(&image, made.block, &secrets, if round == 0 { 40 } else { 8 }, None, &mut d) {
                Ok((n, bad)) => {
                    same += n;
                    if let Some(bad) = bad {
                        if let Ok(keep) = std::env::var("BITLK_KEEP") {
                            let _ = std::fs::write(format!("{}/wrong-{}.img", keep, wrong.len()), &image);
                        }
                        wrong.push(format!("volume {} ({}{}): {}", k, made.what, if round > 0 { ", damaged" } else { "" }, bad));
                    }
                }
                Err(_) => stopped += 1,
            }
        }
    }
    (volumes, same, stopped, wrong)
}

/// Where cryptsetup's test volumes are, if this computer has them.
fn real_folder() -> Option<String> {
    let folder = std::env::var("BITLK_IMAGES").unwrap_or_else(|_| format!("{}/.cache/theos-storage/bitlk/bitlk-images", std::env::var("HOME").unwrap_or_default()));
    std::path::Path::new(&folder).join("images.conf").exists().then_some(folder)
}

/// Each of them with what its `images.conf` says opens it (`all`: every way; else the first
/// of them, and nothing), read whole both ways, against the sum the file gives too.
fn real_volumes(folder: &str, all: bool) -> (usize, usize, Vec<String>) {
    let conf = std::fs::read_to_string(format!("{folder}/images.conf")).unwrap_or_default();
    let mut d = Dice(0x5eed);
    let (mut volumes, mut same) = (0, 0);
    let mut wrong = Vec::new();
    for sec in conf.split("\n[").filter(|s| !s.trim().is_empty()) {
        let name = sec.trim_start_matches('[').split(']').next().unwrap_or("").to_string();
        // (`BITLK_ONLY=<parts of names, with commas between>`: only those.)
        if std::env::var("BITLK_ONLY").is_ok_and(|only| !only.split(',').any(|o| name.contains(o))) {
            continue;
        }
        let get = |k: &str| sec.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let Ok(image) = std::fs::read(format!("{folder}/{name}.img")) else { continue };
        let mut secrets: Vec<(&str, Secret)> = Vec::new();
        if let Some(g) = get("SK_VMK_GUID") {
            secrets.push(("its startup key file", Secret::File(std::fs::read(format!("{folder}/{}.BEK", g.to_uppercase())).unwrap_or_default())));
        }
        secrets.extend(get("RP").map(|t| ("its recovery key", Secret::Typed(t))));
        secrets.extend(get("PW").map(|t| ("its password", Secret::Typed(t))));
        secrets.extend(get("RP2").map(|t| ("its second recovery key", Secret::Typed(t))));
        if !all {
            // (One of them, a different one for each volume in turn.)
            let keep = volumes % secrets.len().max(1);
            secrets = secrets.into_iter().skip(keep).take(1).collect();
        } else {
            secrets.push(("a wrong password", Secret::Typed(String::from("not the password"))));
            secrets.push(("a wrong recovery key", Secret::Typed(String::from("000011-000022-000033-000044-000055-000066-000077-000088"))));
        }
        secrets.push(("nothing", Secret::None));
        volumes += 1;
        // (And what's read is what Windows locked: the sum of all of it, where it opens.)
        let mut plain = Vec::new();
        match same_volume(&image, 512, &secrets, 150, Some(&mut plain), &mut d) {
            Ok((n, bad)) => {
                same += n;
                wrong.extend(bad.map(|b| format!("{}: {}", name, b)));
            }
            Err(at) => wrong.push(format!("{}: the Rust stopped the program {}", name, at)),
        }
        if let (false, Some(want)) = (plain.is_empty(), get("SHA256SUM")) {
            let sum: String = sha256(&plain).iter().map(|b| format!("{b:02x}")).collect();
            if sum != want {
                wrong.push(format!("{}: all of it read has the sum {}, and Windows' has {}", name, sum, want));
            }
            same += 1;
        }
    }
    (volumes, same, wrong)
}

pub fn exact(score: &mut Score, all: bool) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(pieces).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
    let rounds = std::env::var("BITLK_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(150);
    let (volumes, same, stopped, wrong) = made_volumes(rounds);
    let real = real_folder().map(|f| real_volumes(&f, all));
    std::panic::set_hook(quiet);
    score.check(&format!("bitlocker: recovery keys, passwords, keys locked by AES-CCM, startup key files and the stretching are the Rust's ({} times)", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
    score.check(
        &format!("bitlocker: {} made-up volumes of every kind, as they are and damaged: what each says, what opens it and its bytes read are the Rust's ({} things; the Rust stopped the program {} times)", volumes, same, stopped),
        wrong.is_empty(),
        || format!("{} otherwise\n{}", wrong.len(), wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n")),
    );
    match real {
        Some((volumes, same, wrong)) => score.check(
            &format!("bitlocker: {} volumes locked by Windows, opened {} and read whole: the Rust's bytes, and Windows' sums ({} things)", volumes, if all { "every way" } else { "one way each" }, same),
            wrong.is_empty(),
            || format!("{} otherwise\n{}", wrong.len(), wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n")),
        ),
        None => println!("      (bitlocker: no volumes locked by Windows here: cryptsetup's test set goes in ~/.cache/theos-storage/bitlk/bitlk-images)"),
    }
}

/// How long unlocking and reading take, each way.
pub fn speed() {
    let Some(folder) = real_folder() else { return println!("      no volumes locked by Windows here") };
    // (`BITLK_LOOP=<megabytes at a time, or 0 for 4 KB>`: only the volume that opens by itself,
    // read by the part over and over for eight seconds, for a profiler.)
    if let Some(piece) = std::env::var("BITLK_LOOP").ok().and_then(|p| p.parse::<usize>().ok()) {
        let Ok(image) = std::fs::read(format!("{folder}/bitlk-aes-xts-128-clearkey-only.img")) else { return };
        let mut disk = Disk { data: &image, block: 512 };
        let Some(key) = new::detect(&mut disk, 0).and_then(|l| l.unlock(new::Secret::None)) else { return };
        let piece = if piece == 0 { 4096 } else { piece << 20 };
        let mut buf = vec![0u8; piece];
        let (t, mut n, mut at) = (std::time::Instant::now(), 0u64, 0u64);
        while t.elapsed().as_secs() < 8 {
            let _ = key.read(&mut disk, 0, at, &mut buf);
            at = (at + piece as u64 + 61 * 4096) % (64 << 20);
            n += 1;
        }
        return println!("      {} reads of {} bytes, {:.1} millionths of a second each, {:.1} MB a second", n, piece, t.elapsed().as_secs_f64() * 1e6 / n as f64, n as f64 * piece as f64 / 1e6 / t.elapsed().as_secs_f64());
    }
    let conf = std::fs::read_to_string(format!("{folder}/images.conf")).unwrap_or_default();
    for name in ["bitlk-aes-xts-128", "bitlk-aes-xts-256", "bitlk-aes-cbc-128", "bitlk-aes-cbc-elephant-128", "bitlk-aes-xts-128-4k"] {
        let Some(sec) = conf.split("\n[").find(|s| s.trim_start_matches('[').starts_with(&format!("{name}]"))) else { continue };
        let Some(recovery) = sec.lines().find_map(|l| l.strip_prefix("RP=")) else { continue };
        let Ok(image) = std::fs::read(format!("{folder}/{name}.img")) else { continue };
        let (mut one, mut other) = (Disk { data: &image, block: 512 }, Disk { data: &image, block: 512 });
        let (Some(was), Some(is)) = (old::detect(&mut one, 0), new::detect(&mut other, 0)) else { continue };
        let t = std::time::Instant::now();
        let ka = was.unlock(old::Secret::Typed(recovery.trim()));
        let unlock_was = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let kb = is.unlock(new::Secret::Typed(recovery.trim()));
        let unlock_is = t.elapsed().as_secs_f64();
        let (Some(ka), Some(kb)) = (ka, kb) else { continue };
        let mut buf = vec![0u8; 1 << 20];
        let size = (image.len() as u64).min(64 << 20);
        let mut rates = [0.0f64; 4];
        for (k, piece) in [1usize << 20, 4096].into_iter().enumerate() {
            let t = std::time::Instant::now();
            let mut at = 0;
            while at + piece as u64 <= size {
                let _ = ka.read(&mut one, 0, at, &mut buf[..piece]);
                at += if piece == 4096 { 65536 } else { piece as u64 };
            }
            let count = if piece == 4096 { size / 65536 } else { size / piece as u64 };
            rates[2 * k] = if piece == 4096 { t.elapsed().as_secs_f64() * 1e6 / count as f64 } else { size as f64 / 1e6 / t.elapsed().as_secs_f64() };
            let t = std::time::Instant::now();
            let mut at = 0;
            while at + piece as u64 <= size {
                let _ = kb.read(&mut other, 0, at, &mut buf[..piece]);
                at += if piece == 4096 { 65536 } else { piece as u64 };
            }
            rates[2 * k + 1] = if piece == 4096 { t.elapsed().as_secs_f64() * 1e6 / count as f64 } else { size as f64 / 1e6 / t.elapsed().as_secs_f64() };
        }
        println!("      {}: unlocked in {:.2} s by the Rust, {:.2} with Bravo; read at {:.0} MB a second and {:.0}; 4 KB in {:.0} millionths of a second and {:.0}", name, unlock_was, unlock_is, rates[0], rates[1], rates[2], rates[3]);
    }
}
