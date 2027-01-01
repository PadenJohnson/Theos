//! The newest Theos here, or the one before: what the boot loader says it started and why,
//! and this kernel's word that it has reached the desktop.
//!
//! The loader's half is `loader/src/starts.rs`, which says how it goes: an update keeps the
//! kernel it replaces as `boot/lastgood` and writes `new 0` into `boot/starts.txt`; the
//! loader counts the new kernel's starts there; and the kernel (here) writes `good` once
//! it's at the desktop. A new kernel that never writes it is followed by the one before.

use alloc::format;
use alloc::string::String;

use crate::fs;

/// Why the loader started what it did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// A new kernel on trial: this is its `n`th start.
    Try,
    /// The one before, because the new one didn't reach the desktop `n` time(s).
    Failed,
    /// The one before, because the person asked for it as Theos started.
    Asked,
    /// The other of the two, because the one that was due is missing or damaged.
    Damaged,
}

/// What the loader started: the kernel, or the one before (`boot/lastgood`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Started {
    pub last: bool,
    pub why: Why,
    pub n: u8,
}

/// What the loader said, kept for whoever asks later (Settings > About).
static STARTED: crate::sync::Mutex<Option<Started>> = crate::sync::Mutex::new(None);

pub fn set(s: Option<Started>) {
    *STARTED.lock() = s;
}

pub fn started() -> Option<Started> {
    *STARTED.lock()
}

/// From the boot words: the last `theos.started=` (the loader puts its own last, and takes
/// any out that the settings file had). None: an older loader, or nothing being tried.
pub fn told(words: &str) -> Option<Started> {
    let w = words.split_whitespace().filter_map(|w| w.strip_prefix("theos.started=")).last()?;
    let mut it = w.split(',');
    let last = match it.next()? {
        "kernel" => false,
        "lastgood" => true,
        _ => return None,
    };
    let why = match it.next()? {
        "try" => Why::Try,
        "failed" => Why::Failed,
        "asked" => Why::Asked,
        "damaged" => Why::Damaged,
        _ => return None,
    };
    Some(Started { last, why, n: it.next().and_then(|n| n.parse().ok()).unwrap_or(0) })
}

/// Whether the boot loader is one that keeps count at all (it always says the word, empty
/// when nothing is being tried; a loader from before 23 December 2026 says nothing).
pub fn loader_counts(words: &str) -> bool {
    words.split_whitespace().any(|w| w.starts_with("theos.started="))
}

/// What to tell the person, when what's running isn't simply the newest Theos here. (One
/// line of a notice: short enough for a screen 800 across.)
pub fn notice(s: &Started) -> Option<&'static str> {
    Some(match (s.last, s.why) {
        (true, Why::Failed) if s.n < 2 => "The new version didn't finish starting, so this is the one before. It gets one more try next time.",
        (true, Why::Failed) => "The new version didn't start here, twice. This is the one before, until a newer one comes.",
        (true, Why::Asked) => "This is the version from before the last update, as asked for at the start.",
        (true, _) => "The new version's file can't be read, so this is the version before.",
        (false, Why::Damaged) => "The version before can't be read from the drive, so this is the newest.",
        (false, _) => return None,
    })
}

/// The same in a few words, for Settings > About.
pub fn in_short(s: &Started) -> Option<&'static str> {
    Some(match (s.last, s.why) {
        (true, Why::Failed) if s.n < 2 => "The one before (the new one didn't start; one more try next time)",
        (true, Why::Failed) => "The one before (the new one didn't start, twice)",
        (true, Why::Asked) => "The one before (asked for at the start)",
        (true, _) => "The one before (the new one's file is damaged)",
        (false, _) => return None,
    })
}

/// What the file says while a new kernel is unproven, and once it's proven: the first line
/// is all that's read; the rest is for a person who opens it.
pub const NEW: &str = "new 0\r\n(Theos keeps count here. An update wrote \"new 0\"; the boot loader counts this version's starts in that digit; Theos writes \"good\" once it has reached the desktop. A version that doesn't get there is followed by the one before it, boot/lastgood.)\r\n";
pub const GOOD: &str = "good\r\n(Theos keeps count here. This version has reached the desktop. The one before it, if an update kept it, is boot/lastgood: hold the Down arrow or Space as Theos starts to choose it.)\r\n";
/// The file.
pub const FILE: &str = "starts.txt";

/// Whether the file says a new kernel is still unproven (`new` and a digit).
pub fn unproven(text: &[u8]) -> bool {
    text.len() > 4 && text.starts_with(b"new ") && text[4].is_ascii_digit()
}

/// The `boot` folder of a boot partition.
pub fn boot_dir(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev) -> Result<fs::DirEntry, String> {
    let root = vol.root();
    vol.find(dev, &root, "boot").map_err(|e| String::from(e.message()))?.filter(|d| d.is_dir).ok_or_else(|| String::from("the boot partition has no boot folder"))
}

/// What `boot/starts.txt` says (None: there's no such file).
pub fn read(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev, dir: &fs::DirEntry) -> Result<Option<alloc::vec::Vec<u8>>, String> {
    match vol.find(dev, dir, FILE).map_err(|e| String::from(e.message()))? {
        Some(f) if !f.is_dir => vol.read_file(dev, &f).map(Some).map_err(|e| String::from(e.message())),
        _ => Ok(None),
    }
}

/// `boot/starts.txt` replaced safely (or made, where there was none).
pub fn write(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev, dir: &fs::DirEntry, text: &str) -> Result<(), String> {
    replace(vol, dev, dir, FILE, text.as_bytes())
}

/// A file in the `boot` folder replaced safely: written beside (under the same name with
/// `.new` for its ending), read back, then switched in; or made, where there was none.
pub fn replace(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev, dir: &fs::DirEntry, file: &str, data: &[u8]) -> Result<(), String> {
    let staged = format!("{}.new", file.split('.').next().unwrap_or(file));
    let there = vol.find(dev, dir, file).map_err(|e| String::from(e.message()))?.is_some();
    let name = if there { staged.as_str() } else { file };
    let _ = vol.fat_delete(dev, dir, &staged);
    let made = vol.create_file(dev, dir, name, data).map_err(|e| format!("writing {}: {}", file, e.message()))?;
    if vol.read_file(dev, &made).map_err(|e| String::from(e.message()))? != data {
        let _ = vol.fat_delete(dev, dir, name);
        return Err(format!("{} didn't read back as written", file));
    }
    if there {
        vol.fat_swap_in(dev, dir, file, &staged).map_err(|e| format!("switching {}: {}", file, e.message()))?;
    }
    Ok(())
}

/// This kernel has reached the desktop: if the file says a new one is unproven, it says
/// `good` from now on. Ok(true) when it was written, Ok(false) when there was nothing to
/// say (no file, or it says good already).
pub fn prove(vol: &mut fs::Volume, dev: &mut dyn fs::BlockDev) -> Result<bool, String> {
    let dir = boot_dir(vol, dev)?;
    match read(vol, dev, &dir)? {
        Some(text) if unproven(&text) => {
            vol.enable_writes(dev).map_err(|e| String::from(e.message()))?;
            write(vol, dev, &dir, GOOD).map(|()| true)
        }
        _ => Ok(false),
    }
}
