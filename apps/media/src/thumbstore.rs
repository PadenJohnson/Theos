//! What Photos and Videos remember of their files between openings, so they open at once: a
//! small picture of each (a JPEG of a few kilobytes), with what took long to find out (a
//! photo's size, the day it was taken and its fingerprints; a video's length, or why it won't
//! play). Kept in Theos storage, one file for each app ("PhotoThumbs.bin", "VideoThumbs.bin",
//! among Theos's own files that Files doesn't show); a file is known again by its folder,
//! name, size and when it was last changed, so a changed or replaced one is read afresh.
//! (Not by its first cluster: what an app is given there is a handle for that listing.)
//!
//! The file: "THEOSTH1", then for each file: its key (u16 length, UTF-8), four numbers (u64
//! each: what they mean is the app's), a text (u16 length), the picture (u32 length, JPEG; 0
//! for none). Numbers little-endian.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::image::Image;
use crate::photos::Source;

const MAGIC: &[u8; 8] = b"THEOSTH1";
/// Kept below what an app's own file may be (16 MB): at a few kilobytes a picture, thousands.
const MOST: usize = 14 << 20;

#[derive(Clone)]
pub struct Entry {
    pub n: [u64; 4],
    pub text: String,
    pub jpeg: Vec<u8>,
}

#[derive(Default)]
pub struct Store {
    map: BTreeMap<String, Entry>,
    /// Something new to write.
    pub dirty: bool,
}

/// How a file is known again: its folder (in Theos storage), name, size and when it was last
/// changed (none for a file loaded with Theos itself, which is never read twice).
pub fn key(src: &Source) -> Option<String> {
    let (folder, e) = match src {
        Source::Library { dir, entry } => (dir.name.as_str(), entry),
        Source::Usb { entry, .. } | Source::Boot { entry } => ("", entry),
        Source::Memory(_) => return None,
    };
    Some(alloc::format!("{}/{}|{}|{}", folder, e.name, e.size, e.mtime))
}

/// A small picture as kept (JPEG, good enough for a thumbnail).
pub fn jpeg(img: &Image) -> Vec<u8> {
    let mut copy = Image { w: img.w, h: img.h, px: img.px.clone(), opaque: img.opaque };
    crate::edit::encode_jpeg(&mut copy, 85).unwrap_or_default()
}

/// A kept picture back.
pub fn picture(jpeg: &[u8]) -> Option<Image> {
    (!jpeg.is_empty()).then(|| crate::image::decode(jpeg).ok()).flatten()
}

impl Store {
    /// The store as read from its file (an empty one if there's none or it's damaged).
    pub fn parse(bytes: &[u8]) -> Store {
        let mut map = BTreeMap::new();
        if bytes.len() >= 8 && &bytes[..8] == MAGIC {
            let mut at: usize = 8;
            let mut take = |n: usize| -> Option<&[u8]> {
                let s = bytes.get(at..at.checked_add(n)?)?;
                at += n;
                Some(s)
            };
            loop {
                let Some(kl) = take(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) else { break };
                let Some(k) = take(kl).and_then(|b| core::str::from_utf8(b).ok()).map(String::from) else { break };
                let mut n = [0u64; 4];
                let mut ok = true;
                for v in n.iter_mut() {
                    match take(8) {
                        Some(b) => *v = u64::from_le_bytes(b.try_into().unwrap()),
                        None => ok = false,
                    }
                }
                let Some(tl) = take(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) else { break };
                let Some(text) = take(tl).and_then(|b| core::str::from_utf8(b).ok()).map(String::from) else { break };
                let Some(jl) = take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) else { break };
                let Some(jpeg) = take(jl).map(|b| b.to_vec()) else { break };
                if !ok {
                    break;
                }
                map.insert(k, Entry { n, text, jpeg });
            }
        }
        Store { map, dirty: false }
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.map.get(key)
    }

    pub fn put(&mut self, key: String, e: Entry) {
        self.map.insert(key, e);
        self.dirty = true;
    }

    pub fn remove(&mut self, key: &str) {
        if self.map.remove(key).is_some() {
            self.dirty = true;
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// The file to write: the files `here` first (those the app shows now), then the others
    /// it remembers (on a USB drive not plugged in now, say) while there's room.
    pub fn to_bytes(&self, here: &dyn Fn(&str) -> bool) -> Vec<u8> {
        let mut out = Vec::from(&MAGIC[..]);
        for pass in [true, false] {
            for (k, e) in self.map.iter().filter(|(k, _)| here(k) == pass) {
                let size = 2 + k.len() + 32 + 2 + e.text.len() + 4 + e.jpeg.len();
                if out.len() + size > MOST || k.len() > u16::MAX as usize || e.text.len() > u16::MAX as usize {
                    continue;
                }
                out.extend_from_slice(&(k.len() as u16).to_le_bytes());
                out.extend_from_slice(k.as_bytes());
                for v in e.n {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&(e.text.len() as u16).to_le_bytes());
                out.extend_from_slice(e.text.as_bytes());
                out.extend_from_slice(&(e.jpeg.len() as u32).to_le_bytes());
                out.extend_from_slice(&e.jpeg);
            }
        }
        out
    }
}
