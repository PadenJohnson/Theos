//! Turning keyboard scancodes (set 1) into keys for the text editors: characters with Shift
//! and Caps Lock, editing keys, and Ctrl shortcuts. Plus the clipboard the editors share.
//!
//! What a key types comes from the keyboard layout chosen in Settings (40 of them): four
//! characters a key, plain, with Shift, with AltGr (the right Alt) and with both. An accent
//! key that waits for its letter (a "dead key") is held until the next key and the two put
//! together. A second layout can be chosen too (Greek or Russian beside a Latin one, say):
//! Alt+Shift switches between the two. Ctrl shortcuts go by the key's Latin letter whatever
//! the layout types. The layouts, and the turning of a key into what it types, are the
//! kernel's part in Bravo (`parts/keys.bravo` and `layouts.bravo`); here is the state kept
//! between keys, and which layouts are chosen.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use crate::sync::Mutex;

/// The layout chosen, the second one (`usize::MAX`: none), and which of them is in use.
static MAIN: AtomicUsize = AtomicUsize::new(0);
static SECOND: AtomicUsize = AtomicUsize::new(usize::MAX);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// A scancode no keyboard sends, put before a key by the on-screen keyboard: that key types
/// what the US layout has there (the on-screen keys are labelled so), whatever is chosen.
pub const AS_LABELLED: u8 = 0xF1;

/// The layouts' names, in the order Settings keeps them by (read from the part once).
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn layout_names() -> Vec<String> {
    let mut names = NAMES.lock();
    if names.is_empty() {
        *names = crate::parts::layout_names().unwrap_or_default();
    }
    names.clone()
}

/// The layouts chosen in Settings.
pub fn set_layouts(main: usize, second: Option<usize>) {
    let count = layout_names().len().max(1);
    let main = if main < count { main } else { 0 };
    let second = second.filter(|&s| s < count && s != main);
    let on_second = SECOND.load(Relaxed) != usize::MAX && ACTIVE.load(Relaxed) == SECOND.load(Relaxed);
    MAIN.store(main, Relaxed);
    SECOND.store(second.unwrap_or(usize::MAX), Relaxed);
    ACTIVE.store(second.filter(|_| on_second).unwrap_or(main), Relaxed);
}

/// Alt+Shift: the other of the two layouts, where two are chosen. Its name.
pub fn switch_layout() -> Option<String> {
    let (main, second) = (MAIN.load(Relaxed), SECOND.load(Relaxed));
    if second == usize::MAX {
        return None;
    }
    let now = if ACTIVE.load(Relaxed) == main { second } else { main };
    ACTIVE.store(now, Relaxed);
    layout_names().get(now).cloned()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Delete,
    Tab,
    Esc,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Ctrl + a letter or digit (lower case), e.g. Ctrl('s').
    Ctrl(char),
    F(u8),
    /// The Menu (context menu) key.
    Menu,
}

#[derive(Default, Clone, Copy)]
pub struct Keys {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub caps: bool,
    /// The right Alt is held, where the layout gives it characters (then it isn't `alt`).
    pub altgr: bool,
    /// The last byte was 0xE0: this one is an "extended" key (the right Alt, the number
    /// pad's /).
    e0: bool,
    /// The next key types what the US layout has there (`AS_LABELLED` came before it).
    as_labelled: bool,
    /// An accent typed that waits for its letter ('\0': none).
    dead: char,
}

impl Keys {
    /// Feed one scancode; returns the key it makes (key releases and modifiers make none).
    /// (Worked out by the kernel's part in Bravo, `keys.bravo`, for the layout in use.)
    pub fn feed(&mut self, sc: u8) -> Option<Key> {
        let bits = self.bits() & 0x7F;
        let (state, dead, key) = crate::parts::key_fed(bits, self.dead, sc, ACTIVE.load(Relaxed))?;
        let dead = self.dead_from(dead);
        *self = Keys::from_bits(state & 0x7F);
        self.dead = dead;
        key
    }

    /// An accent that waits, kept only if it's one (as `from_bits` keeps it).
    fn dead_from(&self, c: char) -> char {
        if ('\u{300}'..'\u{370}').contains(&c) { c } else { '\0' }
    }

    /// The state as one number, for an app that runs separately and keeps it between keys
    /// (the bits are `appabi::key`'s: Shift 1, Ctrl 2, Alt 4, Caps Lock 8, AltGr 16, the
    /// 0xE0 prefix 32, "as labelled" 64, an accent that waits from bit 8 up).
    pub fn bits(&self) -> u64 {
        self.shift as u64 | (self.ctrl as u64) << 1 | (self.alt as u64) << 2 | (self.caps as u64) << 3 | (self.altgr as u64) << 4 | (self.e0 as u64) << 5 | (self.as_labelled as u64) << 6 | (self.dead as u64) << 8
    }

    /// The state from `bits`' number (anything that isn't one makes a plain state).
    pub fn from_bits(v: u64) -> Keys {
        let bit = |n: u32| v >> n & 1 != 0;
        let dead = char::from_u32((v >> 8) as u32).filter(|c| ('\u{300}'..'\u{370}').contains(c)).unwrap_or('\0');
        Keys { shift: bit(0), ctrl: bit(1), alt: bit(2), caps: bit(3), altgr: bit(4), e0: bit(5), as_labelled: bit(6), dead }
    }
}

/// Text copied in any editor.
pub static CLIPBOARD: Mutex<String> = Mutex::new(String::new());

pub fn copy(s: &str) {
    *CLIPBOARD.lock() = String::from(s);
}

pub fn paste() -> String {
    CLIPBOARD.lock().clone()
}
