//! An audio CD as a folder of WAV files, one per track ("01 Track 1.wav"), so Music can play
//! it and copy it like any other songs. What its CD-Text says, the tracks as files, each
//! file's header and where a file's bytes are on the disc are worked out by the kernel's part
//! `parts/audiocd.bravo`; here, the disc as the drive told of it, and its sectors read (raw CD
//! audio: 44.1 kHz, 16-bit stereo, 2352 bytes a sector).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, DirEntry, FsError};
use crate::parts::{ask, Val};

pub const RAW: usize = 2352;
/// How many sectors are read in one command (as many as fit in 64 KiB).
const AT_ONCE: usize = 27;

#[derive(Clone)]
pub struct Track {
    pub number: u8,
    pub start: u32,
    pub sectors: u32,
}

pub struct AudioCd {
    pub tracks: Vec<Track>,
    pub album: String,
    pub artist: String,
    /// Track titles from CD-Text (empty if the disc has none), by track number.
    pub titles: Vec<(u8, String, String)>,
}

fn record(name: &str, fields: Vec<Val>) -> Val {
    Val::Record(String::from(name), fields)
}

impl AudioCd {
    /// The disc as the part takes it.
    fn told(&self) -> Val {
        let tracks = self.tracks.iter().map(|t| record("Track", vec![Val::Whole(t.number as i64), Val::Whole(t.start as i64), Val::Whole(t.sectors as i64)]));
        let titles = self.titles.iter().map(|(n, title, who)| record("Words", vec![Val::Whole(*n as i64), Val::Text(title.clone()), Val::Text(who.clone())]));
        record("Disc", vec![Val::List(tracks.collect()), Val::Text(self.album.clone()), Val::Text(self.artist.clone()), Val::List(titles.collect())])
    }

    pub fn list(&self) -> Vec<DirEntry> {
        let listed = ask("audiocd", "listed", vec![self.told()]).unwrap_or(Val::Nothing);
        listed.items().iter().map(|f| DirEntry { is_dir: false, size: f.field(1).whole() as u64, ..DirEntry::dir(f.field(0).text(), f.field(2).whole() as u32) }).collect()
    }

    pub fn read_part(&self, dev: &mut dyn BlockDev, file: &DirEntry, offset: u64, len: usize) -> Result<Vec<u8>, FsError> {
        let lies = ask("audiocd", "lies", vec![self.told(), Val::Whole(file.first_cluster as i64), Val::Whole(file.size as i64), Val::Whole(offset as i64), Val::Whole(len as i64)]).filter(|l| !matches!(l, Val::Nothing)).ok_or(FsError::Io)?;
        let mut out = lies.field(0).byte_list();
        let number = |k: usize| lies.field(k).whole().max(0) as usize;
        let (mut sector, mut skip, mut want, mut left) = (number(1) as u64, number(2), number(3), number(4));
        // The sound: whole sectors from the disc, a few at a time.
        while want > 0 && left > 0 {
            let n = (skip + want).div_ceil(RAW).min(AT_ONCE).min(left);
            let mut buf = vec![0u8; n * RAW];
            dev.read_audio(sector, n, &mut buf)?;
            let take = (n * RAW - skip).min(want);
            out.extend_from_slice(&buf[skip..skip + take]);
            (sector, left, want, skip) = (sector + n as u64, left - n, want - take, 0);
        }
        Ok(out)
    }
}

/// CD-Text (from READ TOC format 5): album and track titles and performers.
pub fn parse_cd_text(d: &[u8]) -> (String, String, Vec<(u8, String, String)>) {
    let said = ask("audiocd", "cd_text", vec![Val::Bytes(d.to_vec())]).unwrap_or(Val::Nothing);
    let titles = said.field(3).items().iter().map(|w| (w.field(0).whole() as u8, w.field(1).text(), w.field(2).text())).collect();
    (said.field(1).text(), said.field(2).text(), titles)
}
