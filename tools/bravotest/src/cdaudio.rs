//! Audio CDs: the kernel's part in Bravo (`src/parts/audiocd.bravo`, asked through
//! `src/fs/audiocd.rs`) held to the Rust that did it until 25 December 2026
//! (`reference/audiocd.rs`): what made-up and damaged CD-Text says, discs' tracks as files, and
//! bytes read from anywhere in them off a pretend drive (the headers, the sound, the end, a
//! sector that can't be read).

use crate::fs_new::audiocd as new;
use crate::fs_old::audiocd as old;
use crate::fsshim::{BlockDev, FsError};
use crate::six::Dice;
use crate::Score;

/// A drive whose every sector of sound says where it is, and one that can't be read.
struct Player {
    bad: u64,
    commands: usize,
}

impl BlockDev for Player {
    fn block_size(&self) -> usize {
        2048
    }
    fn read_blocks(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<(), FsError> {
        Err(FsError::Io)
    }
    fn read_audio(&mut self, lba: u64, count: usize, buf: &mut [u8]) -> Result<(), FsError> {
        self.commands += 1;
        if buf.len() != count * old::RAW || count > 27 || (lba..lba + count as u64).contains(&self.bad) {
            return Err(FsError::Io);
        }
        for (k, b) in buf.iter_mut().enumerate() {
            let (sector, at) = (lba + (k / old::RAW) as u64, k % old::RAW);
            *b = (sector.wrapping_mul(31) as usize + at * 7 + at / 256) as u8;
        }
        Ok(())
    }
}

/// CD-Text as a drive hands it over: four bytes, then packs of eighteen.
fn cd_text(d: &mut Dice) -> Vec<u8> {
    let words = ["Abbey Road", "Come Together", "Caf\u{e9}", "", "\t", "What/ever: \"it\"?", " spaces ", "A<B>|C*", "\u{a0}odd\u{85}"];
    let mut out = vec![0u8; 4];
    for kind in [0x80u8, 0x81, *d.pick(&[0x82u8, 0x8F, 0x80, 0x81])] {
        if d.below(6) == 0 {
            continue;
        }
        // The texts of the disc and its tracks, run on, each ending with a nought.
        let mut run = Vec::new();
        // (Now and then far more texts than a disc has tracks: the numbers stop at 255.)
        let many = if d.below(30) == 0 { 150 } else { d.below(9) };
        for _ in 0..many {
            let w = *d.pick(&words);
            run.extend(w.chars().map(|c| c as u32 as u8));
            run.push(0);
        }
        let first = [0u8, 0, 0, 1, 3, 0x81, 250][d.below(7) as usize];
        for (k, piece) in run.chunks(12).enumerate() {
            let mut pack = vec![kind, if k == 0 { first } else { d.next() as u8 }, k as u8, [0u8, 0, 0, 0, 0x10, 0x80, 0x0F][d.below(7) as usize]];
            pack.extend(piece);
            pack.resize(16, 0);
            pack.extend([d.next() as u8, d.next() as u8]);
            out.extend(pack);
        }
    }
    // (Damaged, now and then: bytes changed, or cut short.)
    for _ in 0..d.below(4) {
        match d.below(4) {
            0 if !out.is_empty() => {
                let at = d.below(out.len() as u64) as usize;
                out[at] = d.next() as u8;
            }
            1 => out.truncate(d.below(out.len() as u64 + 1) as usize),
            _ => {}
        }
    }
    out
}

fn same() -> Result<(usize, usize, usize), String> {
    let mut d = Dice(0xcd_da);
    let (mut texts, mut files, mut reads) = (0, 0, 0);
    for round in 0..2500 {
        let text = cd_text(&mut d);
        let (was, is) = (old::parse_cd_text(&text), new::parse_cd_text(&text));
        if was != is {
            return Err(format!("CD-Text {} ({:?}): {:?} by the Rust, {:?} by Bravo", round, text, was, is));
        }
        texts += 1;
        if round % 5 != 0 {
            continue;
        }
        // A disc with those words, or others, and tracks of every length.
        let (album, artist, mut titles) = was;
        if d.below(4) == 0 {
            titles.push((1 + d.below(5) as u8, String::from(*d.pick(&["", "Twice", "Na\u{ef}ve \u{20ac}"])), String::from(*d.pick(&["", "Somebody"]))));
        }
        // (A track said twice, the first time with no title: the first is the one that counts.)
        if d.below(4) == 0 {
            titles.insert(0, (1 + d.below(5) as u8, String::new(), String::from("Nobody")));
            titles.push((1 + d.below(5) as u8, String::from("Later"), String::new()));
        }
        let mut start = d.below(300) as u32;
        let tracks: Vec<(u8, u32, u32)> = (0..d.below(14))
            .map(|k| {
                let sectors = *d.pick(&[0u32, 1, 2, 27, 28, 100, 3000, 20_000, 400_000]) + d.below(40) as u32;
                let t = (if d.below(9) == 0 { 99 } else { k as u8 + 1 }, start, sectors);
                // (No two tracks at one place: no disc has that, and the old Rust took the wrong one of the two.)
                start += (sectors + d.below(3) as u32).max(1);
                t
            })
            .collect();
        let was = old::AudioCd { tracks: tracks.iter().map(|&(number, start, sectors)| old::Track { number, start, sectors }).collect(), album: album.clone(), artist: artist.clone(), titles: titles.clone() };
        let is = new::AudioCd { tracks: tracks.iter().map(|&(number, start, sectors)| new::Track { number, start, sectors }).collect(), album, artist, titles };
        let (la, lb) = (was.list(), is.list());
        let said = |l: &[crate::fsshim::DirEntry]| l.iter().map(|e| (e.name.clone(), e.is_dir, e.size, e.first_cluster, e.loc.clone(), e.mtime)).collect::<Vec<_>>();
        if said(&la) != said(&lb) {
            return Err(format!("disc {}: its tracks as files: {:?} by the Rust, {:?} by Bravo", round, said(&la), said(&lb)));
        }
        files += la.len();
        for file in &la {
            for turn in 0..6 {
                // (Now and then a file said to be shorter than its track: nothing past its end is read.)
                let mut short = file.clone();
                if turn == 5 {
                    short.size -= d.below(6000).min(short.size);
                }
                let file = &short;
                let offset = match d.below(5) {
                    0 => d.below(200),
                    1 => file.size - d.below(5000).min(file.size),
                    2 => file.size + d.below(3000),
                    _ => d.below(file.size + 1),
                };
                // (Never from past a shortened file's end, inside its header: the old Rust stops there, and nothing asks it to.)
                let offset = if turn == 5 { offset.min(file.size) } else { offset };
                let len = *d.pick(&[0usize, 1, 44, 2352, 4096, 65536, 70_000, 300_000]) + d.below(3000) as usize;
                let bad = if d.below(4) == 0 { file.first_cluster as u64 + d.below(2000) } else { u64::MAX };
                let (mut one, mut other) = (Player { bad, commands: 0 }, Player { bad, commands: 0 });
                let (a, b) = (was.read_part(&mut one, file, offset, len), is.read_part(&mut other, file, offset, len));
                if a != b || one.commands != other.commands {
                    return Err(format!("disc {}, {:?} ({} bytes), {} bytes from {}: {:?} by the Rust in {} commands, {:?} by Bravo in {}", round, file.name, file.size, len, offset, a.map(|v| v.len()), one.commands, b.map(|v| v.len()), other.commands));
                }
                reads += 1;
            }
        }
    }
    Ok((texts, files, reads))
}

pub fn exact(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    if std::env::var("CD_LOUD").is_err() { std::panic::set_hook(Box::new(|_| {})); }
    let done = std::panic::catch_unwind(same).unwrap_or_else(|e| Err(format!("something stopped the program: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
    std::panic::set_hook(quiet);
    let (texts, files, reads) = done.clone().unwrap_or((0, 0, 0));
    score.check(&format!("audio CDs: what {} CD-Texts say, {} tracks as files and {} readings from them are the Rust's", texts, files, reads), done.is_ok(), || done.clone().err().unwrap_or_default());
}
