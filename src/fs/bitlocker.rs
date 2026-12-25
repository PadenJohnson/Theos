//! BitLocker, read-only: Windows' disk encryption. Many Windows 11 PCs encrypt their disk
//! out of the box ("device encryption"), and USB drives can be locked with "BitLocker To Go".
//! Theos unlocks a volume with its 48-digit recovery key, its password, or its startup key
//! file (a .BEK file on a USB stick), and then reads it like any other drive; one whose
//! protection is suspended opens by itself. Nothing is ever written to it.
//!
//! What a volume says of itself, what opens it, and its sectors opened are worked out by the
//! kernel's part `parts/bitlocker.bravo`, which reads the locked volume itself. Here: what it
//! says kept for whoever asks, what the person has handed over, and the drive's blocks read
//! for it.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{BlockDev, FsError};
use crate::bravo::run::Host;
use crate::bravo::share::Counted;
use crate::parts::{self, Value};

/// The most the part is given in one go.
const MOST: u64 = 64 << 20;

/// The locked volume as the part reads it: its bytes, from block `start` of the drive on.
struct Raw<'a> {
    dev: &'a mut dyn BlockDev,
    start: u64,
    /// Why the last reading that went wrong did.
    problem: Option<FsError>,
}

impl Host for Raw<'_> {
    fn show(&mut self, line: &str) {
        kprintln!("{}", line);
    }

    fn kit(&mut self, kit: &str, function: &str, args: &[Value]) -> Result<Value, String> {
        if function != "read_drive" {
            return Err(alloc::format!("`{}` is one of the `{}` sub-language's words, which a locked drive doesn't answer", function, kit));
        }
        let number = |k: usize| args.get(k).map_or(0, Value::whole) as u64;
        let (at, n, bs) = (number(0), number(1), self.dev.block_size() as u64);
        // (Whole blocks, as it always asks.)
        if at % bs != 0 || n % bs != 0 || n > MOST {
            return Ok(Value::Nothing);
        }
        let mut buf = vec![0u8; n as usize];
        let read = (at / bs).checked_add(self.start).ok_or(FsError::Io).and_then(|block| self.dev.read_blocks(block, &mut buf));
        Ok(match read {
            Ok(()) => Value::of_bytes(buf),
            Err(e) => {
                self.problem = Some(e);
                Value::Nothing
            }
        })
    }
}

/// (For what the part works out without the drive: it only has something to say.)
struct Says;

impl Host for Says {
    fn show(&mut self, line: &str) {
        kprintln!("{}", line);
    }
}

/// One of the part's functions asked: what it gives (none: nothing, or it stopped, which is
/// logged).
fn asked(function: &str, args: Vec<Value>, host: &mut dyn Host) -> Option<Value> {
    match parts::ask_with("bitlocker", function, args, host) {
        Ok(Value::Nothing) => None,
        Ok(v) => Some(v),
        Err(why) => {
            kprintln!("bitlocker: {}", why);
            None
        }
    }
}

fn texts(v: Option<Value>) -> Vec<String> {
    v.map_or(Vec::new(), |v| v.items().iter().map(|t| String::from(t.text())).collect())
}

/// A BitLocker volume before it's unlocked.
#[derive(Clone)]
pub struct Locked {
    /// As the part keeps it.
    told: Value,
    /// What Windows called it ("DESKTOP-1AB2C3D C: 04/12/2026"), to tell volumes apart.
    pub description: String,
    /// The volume's own number (shown with the recovery key, to find the right one; the
    /// kernel shows `short_id`, the check that holds the part to the Rust reads this).
    #[allow(dead_code)]
    pub id: [u8; 16],
    /// Being encrypted or decrypted, or "encrypt on write": not opened.
    pub unusual: Option<String>,
    needs: Vec<String>,
    clear: bool,
    key_files: Vec<String>,
    number: String,
}

/// Whether the volume starting at `start` is BitLocker's.
pub fn detect(dev: &mut dyn BlockDev, start: u64) -> Option<Locked> {
    let block = dev.block_size() as i64;
    let told = asked("found", vec![Value::Whole(block)], &mut Raw { dev, start, problem: None })?;
    let said = |k: usize| told.field(k).map_or("", Value::text);
    let mut id = [0u8; 16];
    let bytes = told.field(1).map_or(&[][..], Value::bytes);
    id.copy_from_slice(bytes.get(..16)?);
    let one = |function: &str| asked(function, vec![told.clone()], &mut Says);
    Some(Locked {
        description: String::from(said(0)),
        id,
        unusual: Some(String::from(said(12))).filter(|why| !why.is_empty()),
        needs: texts(one("needs")),
        clear: one("has_clear_key").is_some_and(|v| v.truth()),
        key_files: texts(one("key_files")),
        number: one("number_of").map_or(String::new(), |v| String::from(v.text())),
        told,
    })
}

/// What a person can unlock a volume with.
pub enum Secret<'a> {
    /// What was typed: a recovery key (48 digits) or a password.
    Typed(&'a str),
    /// A startup key file (.BEK).
    File(&'a [u8]),
    /// Nothing: only a suspended protector's clear key.
    None,
}

impl Locked {
    /// What opens it, for asking the person: "password", "recovery key"...
    pub fn needs(&self) -> Vec<String> {
        self.needs.clone()
    }

    pub fn has_clear_key(&self) -> bool {
        self.clear
    }

    /// The volume's number as Windows shows it next to its recovery key: the first part of
    /// "Key ID" / "Identifier" (8 hex digits).
    pub fn short_id(&self) -> String {
        self.number.clone()
    }

    /// The startup key file name Windows saved for this volume ("<GUID>.BEK"), if it has one.
    pub fn bek_names(&self) -> Vec<String> {
        self.key_files.clone()
    }

    /// Unlock: the key for reading the volume, or None if the secret doesn't open it.
    /// (A password or recovery key takes a few seconds: that's BitLocker's design.)
    pub fn unlock(&self, secret: Secret) -> Option<Key> {
        let (how, typed, file) = match secret {
            Secret::None => (0, "", &[][..]),
            Secret::Typed(t) => (1, t, &[][..]),
            Secret::File(f) => (2, "", f),
        };
        let told = asked("unlocked", vec![self.told.clone(), Value::Whole(how), Value::Text(Counted::new(String::from(typed))), Value::of_bytes(file.to_vec())], &mut Says)?;
        let size = told.field(7).map_or(0, Value::whole) as u64;
        Some(Key { told, size })
    }
}

/// An unlocked volume's key and layout, as the part keeps them.
pub struct Key {
    told: Value,
    #[allow(dead_code)]
    pub size: u64,
}

impl Key {
    /// Bytes `at` on of the unlocked volume (on `dev` from block `start`), decrypted.
    pub fn read(&self, dev: &mut dyn BlockDev, start: u64, at: u64, out: &mut [u8]) -> Result<(), FsError> {
        if out.is_empty() {
            return Ok(());
        }
        let block = dev.block_size() as i64;
        let mut raw = Raw { dev, start, problem: None };
        match asked("read", vec![self.told.clone(), Value::Whole(block), Value::Whole(at as i64), Value::Whole(out.len() as i64)], &mut raw) {
            Some(v) if v.bytes().len() == out.len() => {
                out.copy_from_slice(v.bytes());
                Ok(())
            }
            _ => Err(raw.problem.unwrap_or(FsError::Io)),
        }
    }
}

/// A device that reads an unlocked volume decrypted, from block 0 (for mounting it).
pub struct Decrypting<'a> {
    pub dev: &'a mut dyn BlockDev,
    pub start: u64,
    pub key: &'a Key,
}

impl BlockDev for Decrypting<'_> {
    fn block_size(&self) -> usize {
        self.dev.block_size()
    }
    fn read_blocks(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), FsError> {
        let at = lba * self.dev.block_size() as u64;
        self.key.read(self.dev, self.start, at, buf)
    }
}
