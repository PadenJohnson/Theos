//! The locked-file format's checks: every awkward length there and back, every bit of a
//! small file changed, pieces moved about, the ways in added and taken away, a kind of
//! slot from a later Theos, and twenty thousand damaged headers.

/// Bytes that look random and are the same every run (tests only).
struct Fake(u64);
impl Fake {
    fn fill(&mut self, out: &mut [u8]) {
        for b in out {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            *b = (self.0 >> 24) as u8;
        }
    }
}

/// Every check; how many failed.
pub fn run() -> i32 {
    use crate::math::argon2::Cost;
    use crate::lock::{begin, begin_with, is_locked, lock, open, reslot, slots, unlock, About, Cipher, How, Kind, Sealer, Secret, What, Why, HEADER_MOST};
    let cost = Cost { memory: 64, passes: 1, lanes: 1 };
    let how = How { cipher: Cipher::XChaCha20Poly1305, chunk: 12, cost };
    let mut fake = Fake(0x1234_5678_9abc_def1);
    let mut checks = 0;
    let mut bad = 0;
    let mut check = |name: &str, ok: bool| {
        checks += 1;
        if !ok {
            bad += 1;
            println!("FAIL  {}", name);
        }
    };
    // (As a small computer would: nothing over 8 MiB at once.)
    let mut room = |bytes: usize| bytes <= 8 << 20;
    let about = About::file("Letter to Ann.txt", 0x5B8F_6A21);
    let pass = Secret::Passphrase("correct horse");
    // Round trips at every awkward length.
    for n in [0usize, 1, 15, 16, 17, 4095, 4096, 4097, 8191, 8192, 8193, 20000] {
        let mut plain = vec![0u8; n];
        fake.fill(&mut plain);
        let locked = lock(&plain, &[(Secret::Passphrase("correct horse"), "passphrase")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
        let back = unlock(&locked, &pass, &mut room);
        check(&format!("{} bytes come back, with their name and date", n), back == Ok((about.clone(), plain.clone())));
        check(&format!("{} bytes: a wrong passphrase", n), unlock(&locked, &Secret::Passphrase("correct horsf"), &mut room) == Err(Why::WrongSecret));
        check(&format!("{} bytes: a key where a passphrase is wanted", n), unlock(&locked, &Secret::Key(&[7; 32]), &mut room) == Err(Why::WrongSecret));
        check(&format!("{} bytes: nothing of them shows", n), n < 16 || !locked.windows(16).any(|w| w == &plain[..16]));
        check(&format!("{} bytes: the name doesn't show", n), !locked.windows(6).any(|w| w == b"Letter"));
        // As long as it's said it will be.
        let o = open(&locked, &pass, &mut room).unwrap();
        check(&format!("{} bytes: the length is what was foretold", n), locked.len() as u64 == o.begins() as u64 + Sealer::locked_len(o.chunk(), n as u64) && o.pieces(locked.len() as u64).map(|p| p.1) == Ok(n as u64));
        // Cut short anywhere, or with something added.
        for cut in [1usize, 16, 17, locked.len() / 2] {
            if cut < locked.len() {
                check(&format!("{} bytes cut short by {}", n, cut), unlock(&locked[..locked.len() - cut], &pass, &mut room).is_err());
            }
        }
        let mut more = locked.clone();
        more.extend_from_slice(&[0u8; 16]);
        check(&format!("{} bytes with more on the end", n), unlock(&more, &pass, &mut room).is_err());
    }
    // Every single bit of a small locked file: changed, it doesn't open.
    let plain = b"The quick brown fox jumps over the lazy dog, twice over the lazy dog.".to_vec();
    let locked = lock(&plain, &[(Secret::Passphrase("pass"), "me")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    let pass = Secret::Passphrase("pass");
    let mut opened = 0;
    for at in 0..locked.len() {
        for bit in 0..8 {
            let mut changed = locked.clone();
            changed[at] ^= 1 << bit;
            if unlock(&changed, &pass, &mut room).is_ok() {
                opened += 1;
            }
        }
    }
    check(&format!("no bit of {} bytes can be changed unseen ({} opened)", locked.len(), opened), opened == 0);
    // Pieces swapped, dropped from the middle, or brought from another file.
    let mut long = vec![0u8; 3 * 4096 + 100];
    fake.fill(&mut long);
    let a = lock(&long, &[(Secret::Passphrase("pass"), "me")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    let head = a.len() - (3 * (4096 + 16) + 100 + 16);
    let piece = 4096 + 16;
    let mut swapped = a.clone();
    let (first, second) = (a[head..head + piece].to_vec(), a[head + piece..head + 2 * piece].to_vec());
    swapped[head..head + piece].copy_from_slice(&second);
    swapped[head + piece..head + 2 * piece].copy_from_slice(&first);
    check("pieces in another order", unlock(&swapped, &pass, &mut room) == Err(Why::Damaged));
    let mut dropped = a[..head + piece].to_vec();
    dropped.extend_from_slice(&a[head + 2 * piece..]);
    check("a piece dropped from the middle", unlock(&dropped, &pass, &mut room) == Err(Why::Damaged));
    let ends_early = a[..head + 2 * piece].to_vec();
    check("the last pieces dropped", unlock(&ends_early, &pass, &mut room) == Err(Why::Damaged));
    let b = lock(&long, &[(Secret::Passphrase("pass"), "me")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    check("the same bytes locked twice look different", a != b && a[head..head + 64] != b[head..head + 64]);
    let mut spliced = a.clone();
    spliced[head..head + piece].copy_from_slice(&b[head..head + piece]);
    check("a piece from another file", unlock(&spliced, &pass, &mut room) == Err(Why::Damaged));
    // Piece by piece, as a big file is: locked in a stream, and read in any order.
    let (header, mut sealer) = begin(&[(Secret::Passphrase("pass"), "me")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    let mut file = header.clone();
    let mut places = Vec::new();
    for (k, p) in long.chunks(4096).enumerate() {
        places.push(file.len());
        file.extend_from_slice(&sealer.piece(p, k == 3).unwrap());
    }
    check("a stream: nothing after the last piece", sealer.ended() && sealer.piece(b"x", true).is_none());
    check("a stream: the whole opens", unlock(&file, &pass, &mut room) == Ok((about.clone(), long.clone())));
    let o = open(&file[..header.len()], &pass, &mut room).unwrap();
    check("a stream: opened from its header alone", o.begins() == header.len() && o.chunk() == 4096 && o.pieces(file.len() as u64) == Ok((4, long.len() as u64)) && o.about == about);
    let mut ok = true;
    for k in [3u32, 0, 2, 1, 2] {
        let (at, n) = o.place(k);
        ok &= at as usize == places[k as usize];
        let sealed = &file[at as usize..file.len().min(at as usize + n)];
        ok &= o.piece(k, k == 3, sealed).as_deref() == Ok(&long[k as usize * 4096..long.len().min((k as usize + 1) * 4096)]);
    }
    check("a stream: any piece, in any order", ok);
    let (at, n) = o.place(1);
    let sealed = &file[at as usize..at as usize + n];
    check("a stream: a piece read as another, or as the last, doesn't open", o.piece(2, false, sealed) == Err(Why::Damaged) && o.piece(1, true, sealed) == Err(Why::Damaged));
    // Several pieces at once (one to a core, where cores are to be had) give the bytes one
    // at a time gives, and open the same; a changed byte among them, and nothing is given.
    for len in [0usize, 1, 4095, 4096, 4097, 5 * 4096, 5 * 4096 + 77, 32 * 4096] {
        let mut plain = vec![0u8; len];
        fake.fill(&mut plain);
        let (mut f1, mut f2) = (Fake(len as u64 + 9), Fake(len as u64 + 9));
        let (h1, mut one) = begin(&[(Secret::Key(&[9; 32]), "k")], &how, &about, &mut |b| f1.fill(b), &mut room).unwrap();
        let (h2, mut many) = begin(&[(Secret::Key(&[9; 32]), "k")], &how, &about, &mut |b| f2.fill(b), &mut room).unwrap();
        let n = len.div_ceil(4096).max(1);
        let mut a = Vec::new();
        for k in 0..n {
            a.extend_from_slice(&one.piece(&plain[(k * 4096).min(len)..len.min((k + 1) * 4096)], k + 1 == n).unwrap());
        }
        let cut = if n > 2 { n / 2 * 4096 } else { 0 };
        let mut b = if cut > 0 { many.pieces(&plain[..cut], false).unwrap() } else { Vec::new() };
        b.extend_from_slice(&many.pieces(&plain[cut..], true).unwrap());
        let o = open(&h1, &Secret::Key(&[9; 32]), &mut room).unwrap();
        let mut changed = b.clone();
        let at = changed.len() / 2;
        changed[at] ^= 1;
        let middle = n <= 2 || o.pieces_from(1, &b[4112..3 * 4112], false) == Ok(plain[4096..3 * 4096].to_vec());
        check(&format!("{} bytes: pieces at once are the same as one at a time, and open the same", len), h1 == h2 && a == b && o.pieces_from(0, &b, true) == Ok(plain.clone()) && middle && many.ended() && many.pieces(&plain, true).is_none());
        check(&format!("{} bytes: a changed byte among pieces opened at once, and nothing is given", len), o.pieces_from(0, &changed, true) == Err(Why::Damaged) && (n < 2 || o.pieces_from(0, &b[..b.len() - 1], true).is_err()));
    }
    let (_, mut s2) = begin(&[(Secret::Passphrase("pass"), "me")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    check("a stream: a short piece that isn't the last is refused", s2.piece(&long[..100], false).is_none() && s2.piece(&long[..5000], true).is_none());
    // Several ways in.
    let key = [9u8; 32];
    let both = lock(&plain, &[(Secret::Passphrase("pass"), "Ann"), (Secret::Key(&key), "on the stick")], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    check("opens by the passphrase", unlock(&both, &pass, &mut room).map(|p| p.1) == Ok(plain.clone()));
    check("opens by the key", unlock(&both, &Secret::Key(&key), &mut room).map(|p| p.1) == Ok(plain.clone()));
    check("not by another key", unlock(&both, &Secret::Key(&[8; 32]), &mut room) == Err(Why::WrongSecret));
    let said = slots(&both).unwrap();
    check("says what opens it", said.len() == 2 && said[0].kind == Kind::Passphrase && said[0].label == "Ann" && said[1].kind == Kind::Key && said[1].label == "on the stick");
    check("known for a locked file by its first bytes", is_locked(&both[..10]) && !is_locked(b"THEOSLOCK") && !is_locked(b"PK\x03\x04 and so on"));
    // A way in added later, by someone who can open it.
    let all = |_: usize| true;
    let added = reslot(&locked, &pass, &all, &[(Secret::Passphrase("second"), "Bo")], cost, &mut |b| fake.fill(b), &mut room).unwrap();
    check("after adding: the old way in", unlock(&added, &pass, &mut room) == Ok((about.clone(), plain.clone())));
    check("after adding: the new way in", unlock(&added, &Secret::Passphrase("second"), &mut room) == Ok((about.clone(), plain.clone())));
    check("adding needs a way in", reslot(&locked, &Secret::Passphrase("wrong"), &all, &[(Secret::Passphrase("second"), "Bo")], cost, &mut |b| fake.fill(b), &mut room).is_none());
    // (The old pieces under the new header, and the other way about: neither opens.)
    let old_head = locked.len() - (plain.len() + 16);
    let new_head = added.len() - (plain.len() + 16);
    let mut mixed = added[..new_head].to_vec();
    mixed.extend_from_slice(&locked[old_head..]);
    check("old pieces under the new header", unlock(&mixed, &pass, &mut room).is_err());
    // A way in taken away: the passphrase changed.
    let changed = reslot(&added, &Secret::Passphrase("second"), &|k| k == 1, &[], cost, &mut |b| fake.fill(b), &mut room).unwrap();
    check("a way in taken away: it's out, the other stays", unlock(&changed, &pass, &mut room) == Err(Why::WrongSecret) && unlock(&changed, &Secret::Passphrase("second"), &mut room).is_ok() && slots(&changed).unwrap().len() == 1);
    check("the last way in can't be taken away", reslot(&changed, &Secret::Passphrase("second"), &|_| false, &[], cost, &mut |b| fake.fill(b), &mut room).is_none());
    let swapped = reslot(&locked, &pass, &|_| false, &[(Secret::Passphrase("new words"), "me")], cost, &mut |b| fake.fill(b), &mut room).unwrap();
    check("a passphrase changed in one go", unlock(&swapped, &pass, &mut room) == Err(Why::WrongSecret) && unlock(&swapped, &Secret::Passphrase("new words"), &mut room) == Ok((about.clone(), plain.clone())));
    // Sixteen ways in and no more.
    let mut many = locked.clone();
    for k in 1..16 {
        let key = [k as u8; 32];
        many = reslot(&many, &pass, &all, &[(Secret::Key(&key), "key")], cost, &mut |b| fake.fill(b), &mut room).unwrap();
    }
    check("sixteen ways in: every one opens", (1..16).all(|k| unlock(&many, &Secret::Key(&[k as u8; 32]), &mut room).is_ok()) && unlock(&many, &pass, &mut room).is_ok() && many.len() < HEADER_MOST);
    check("a seventeenth is refused", reslot(&many, &pass, &all, &[(Secret::Key(&[77; 32]), "key")], cost, &mut |b| fake.fill(b), &mut room).is_none());
    // A kind of slot from a later Theos: stepped over, and the file still opens by a
    // kind this one knows; and it's kept, as it is, when the ways in are changed.
    let (mut future, mut sealer) = begin_with(&[(Secret::Passphrase("pass"), "me")], &[(9, &[1, 2, 3, 4, 5])], &how, &about, &mut |b| fake.fill(b), &mut room).unwrap();
    future.extend_from_slice(&sealer.piece(&plain, true).unwrap());
    check("a slot of a kind from a later Theos: the file still opens by its passphrase", unlock(&future, &pass, &mut room) == Ok((about.clone(), plain.clone())));
    let said = slots(&future).unwrap();
    check("and it's listed as a kind this Theos doesn't know", said.len() == 2 && said[0].kind == Kind::Other(9) && said[1].kind == Kind::Passphrase);
    let kept = reslot(&future, &pass, &all, &[(Secret::Key(&key), "key")], cost, &mut |b| fake.fill(b), &mut room).unwrap();
    check("and kept when a way in is added", slots(&kept).map(|s| s.iter().map(|x| x.kind).collect::<Vec<_>>()) == Ok(vec![Kind::Other(9), Kind::Passphrase, Kind::Key]) && kept.windows(8).any(|w| w == [9, 5, 0, 1, 2, 3, 4, 5]) && unlock(&kept, &Secret::Key(&key), &mut room).is_ok());
    check("kinds this file makes can't be given as others", begin_with(&[(Secret::Passphrase("pass"), "me")], &[(1, &[0; 8])], &how, &about, &mut |b| fake.fill(b), &mut room).is_none());
    // Names: long ones are cut at a whole letter, and what a file is comes back.
    let long_name: String = "é".repeat(700);
    let key_file = lock(&[5u8; 32], &[(Secret::Passphrase("pass"), "me")], &how, &About { name: long_name.clone(), time: 7, what: What::FolderKey }, &mut |b| fake.fill(b), &mut room).unwrap();
    let (a2, bytes) = unlock(&key_file, &pass, &mut room).unwrap();
    check("a folder's key: said to be one, its long name cut at a whole letter", a2.what == What::FolderKey && a2.time == 7 && a2.name == "é".repeat(500) && bytes == [5u8; 32]);
    // What isn't a locked file, and one from the future.
    check("not a locked file", unlock(b"hello, world, this is only words", &Secret::Passphrase("x"), &mut room) == Err(Why::NotLocked));
    let mut newer = locked.clone();
    newer[10] = 2;
    check("a newer kind", unlock(&newer, &pass, &mut room) == Err(Why::Newer));
    check("no memory for the passphrase's work", unlock(&locked, &pass, &mut |_| false) == Err(Why::NoMemory));
    // Headers with nonsense in them never panic, whatever's changed.
    let mut survived = 0;
    for round in 0..20000u32 {
        let mut junk = both.clone();
        for _ in 0..1 + round % 4 {
            let mut r = [0u8; 3];
            fake.fill(&mut r);
            let at = (u16::from_le_bytes([r[0], r[1]]) as usize) % junk.len().min(220);
            junk[at] = r[2];
        }
        if round % 5 == 0 {
            junk.truncate((round as usize * 7) % junk.len());
        }
        let _ = slots(&junk);
        if unlock(&junk, &Secret::Key(&key), &mut room).is_ok() && junk != both {
            survived += 1;
        }
    }
    check(&format!("20,000 headers with bytes changed: none opens ({} did)", survived), survived == 0);
    println!("{} checks, {} failed", checks, bad);
    (bad > 0) as i32
}

