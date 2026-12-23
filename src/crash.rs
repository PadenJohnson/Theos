//! Crash screen: if the kernel panics, show what happened directly on the framebuffer
//! (no heap use) so problems on real PCs can be reported from a photo of the screen.
//!
//! Its letters are made when Theos starts (`prepare`: the fixed-width face's, in three
//! sizes), so that showing a crash needs no memory, no lock and none of the font code,
//! any of which may be what went wrong. (Until December 2026 they were ready-made bitmaps
//! from a library.)

use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The three sizes of letter the screen is written in: a cell's height in pixels
/// (`gfx::mono_cell` says how wide such a cell is, and how big its letters are).
#[derive(Clone, Copy)]
enum Tall {
    T16 = 0,
    T20 = 1,
    T32 = 2,
}

impl Tall {
    fn px(self) -> u8 {
        [16, 20, 32][self as usize]
    }
    /// A cell's width in pixels.
    fn wide(self) -> usize {
        crate::gfx::mono_cell(self.px()).0 as usize
    }
}

/// The printable ASCII characters (space to `~`), each in the three sizes: how much of
/// each pixel of its cell the letter covers (0 to 255), a row after another. `at`: where
/// each size's letters start.
struct Letters {
    at: [usize; 3],
    cover: Vec<u8>,
}

static LETTERS: crate::sync::Once<Letters> = crate::sync::Once::new();

/// Make the crash screen's letters (once, when Theos starts and has its memory).
pub fn prepare() {
    LETTERS.call_once(|| {
        let mut letters = Letters { at: [0; 3], cover: Vec::new() };
        let mut fonts = crate::font::FONTS.lock();
        for size in [Tall::T16, Tall::T20, Tall::T32] {
            letters.at[size as usize] = letters.cover.len();
            let (wide, per_em, base) = crate::gfx::mono_cell(size.px());
            let (wide, tall) = (wide as usize, size.px() as usize);
            for code in 0x20u8..0x7F {
                let mut cell = vec![0u8; wide * tall];
                let g = fonts.glyph(crate::font::Face::Mono, code as char, per_em);
                // (As `Canvas::mono_char` places it: in the middle of the cell, standing on
                // its line.)
                let left = ((wide as i32 * 64 - g.adv) / 2 + 32).div_euclid(64) + g.xmin;
                let top = base - g.ymin - g.h as i32;
                for gy in 0..g.h {
                    for gx in 0..g.w {
                        let (x, y) = (left + gx as i32, top + gy as i32);
                        if x >= 0 && (x as usize) < wide && y >= 0 && (y as usize) < tall {
                            cell[y as usize * wide + x as usize] = g.cov[gy * g.w + gx];
                        }
                    }
                }
                letters.cover.extend_from_slice(&cell);
            }
        }
        letters
    });
}

static FB_BASE: AtomicU64 = AtomicU64::new(0);
static FB_W: AtomicUsize = AtomicUsize::new(0);
static FB_H: AtomicUsize = AtomicUsize::new(0);
static FB_PITCH: AtomicUsize = AtomicUsize::new(0);
static FB_SHIFTS: AtomicU64 = AtomicU64::new(0);
/// How the picture is turned onto the panel (`screen::Turn`, as a number), and the panel's
/// own width and height: a panel on its side shows the crash screen the right way up too.
static FB_TURN: AtomicUsize = AtomicUsize::new(0);
static FB_PANEL_W: AtomicUsize = AtomicUsize::new(0);
static FB_PANEL_H: AtomicUsize = AtomicUsize::new(0);

/// Remember where the screen is (called once at boot, and when the picture's size changes):
/// its width and height as the desktop has them, how it's turned, and the panel's own.
#[allow(clippy::too_many_arguments)]
pub fn set_framebuffer(base: *mut u8, w: usize, h: usize, pitch: usize, r: u8, g: u8, b: u8, turn: crate::screen::Turn, panel: (usize, usize)) {
    FB_BASE.store(base as u64, Relaxed);
    FB_W.store(w, Relaxed);
    FB_H.store(h, Relaxed);
    FB_PITCH.store(pitch, Relaxed);
    FB_SHIFTS.store((r as u64) << 16 | (g as u64) << 8 | b as u64, Relaxed);
    FB_TURN.store(turn.number() as usize, Relaxed);
    FB_PANEL_W.store(panel.0, Relaxed);
    FB_PANEL_H.store(panel.1, Relaxed);
}

struct Fb {
    base: *mut u8,
    w: usize,
    h: usize,
    pitch: usize,
    sh: (u32, u32, u32),
}

impl Fb {
    fn get() -> Option<Fb> {
        let base = FB_BASE.load(Relaxed) as *mut u8;
        if base.is_null() {
            return None;
        }
        let s = FB_SHIFTS.load(Relaxed);
        Some(Fb {
            base,
            w: FB_W.load(Relaxed),
            h: FB_H.load(Relaxed),
            pitch: FB_PITCH.load(Relaxed),
            sh: ((s >> 16) as u32 & 0xFF, (s >> 8) as u32 & 0xFF, s as u32 & 0xFF),
        })
    }
    fn put(&self, x: usize, y: usize, rgb: u32) {
        if x < self.w && y < self.h {
            let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
            let px = r << self.sh.0 | g << self.sh.1 | b << self.sh.2;
            let (x, y) = crate::screen::Turn::of_number(FB_TURN.load(Relaxed) as u8).spot(x, y, FB_PANEL_W.load(Relaxed), FB_PANEL_H.load(Relaxed));
            unsafe { core::ptr::write_volatile(self.base.add(y * self.pitch + x * 4) as *mut u32, px) };
        }
    }
    fn fill(&self, x: usize, y: usize, w: usize, h: usize, rgb: u32) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.put(xx, yy, rgb);
            }
        }
    }
    /// Draw ASCII text on the screen's one colour `bg`; returns the x after the last
    /// character. Bold letters are the same letters struck twice, a pixel apart.
    fn text(&self, x: usize, y: usize, s: &[u8], size: Tall, bold: bool, rgb: u32, bg: u32) -> usize {
        let Some(letters) = LETTERS.get() else { return x };
        let (cw, tall) = (size.wide(), size.px() as usize);
        let mix = |cover: u32, shift: u32| (((rgb >> shift) & 255) * cover + ((bg >> shift) & 255) * (255 - cover)) / 255;
        let mut cx = x;
        for &ch in s {
            let c = if (0x20..0x7F).contains(&ch) { ch } else if ch == b'\n' { b' ' } else { b'?' };
            if cx + cw > self.w {
                break;
            }
            let at = letters.at[size as usize] + (c - 0x20) as usize * cw * tall;
            let Some(cell) = letters.cover.get(at..at + cw * tall) else { break };
            for gy in 0..tall {
                for gx in 0..cw {
                    let here = cell[gy * cw + gx] as u32;
                    let before = if bold && gx > 0 { cell[gy * cw + gx - 1] as u32 } else { 0 };
                    let cover = here.max(before);
                    if cover > 8 {
                        self.put(cx + gx, y + gy, mix(cover, 16) << 16 | mix(cover, 8) << 8 | mix(cover, 0));
                    }
                }
            }
            cx += cw;
        }
        cx
    }
}

/// Fixed-size text buffer for formatting without the heap.
struct StackStr {
    buf: [u8; 600],
    len: usize,
}

impl Write for StackStr {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Draw the crash screen. Safe to call from the panic handler.
pub fn show(info: &core::panic::PanicInfo) {
    let Some(fb) = Fb::get() else { return };
    let bg = 0x4A1414;
    fb.fill(0, 0, fb.w, fb.h, bg);
    let white = 0xFFFFFF;
    let dim = 0xE0B0B0;
    let mut y = 40;
    fb.text(40, y, b"Theos stopped because of a problem.", Tall::T32, true, white, bg);
    y += 50;
    fb.text(40, y, b"Your photos and files are safe. Please take a picture of this screen, then restart the computer.", Tall::T16, false, dim, bg);
    let mut build = StackStr { buf: [0; 600], len: 0 };
    let _ = write!(build, "Theos {}, build {} ({})", crate::stamp::version(), crate::stamp::build_number(), crate::stamp::build());
    let bw = build.len * Tall::T16.wide();
    fb.text(fb.w.saturating_sub(40 + bw), 52, &build.buf[..build.len], Tall::T16, false, dim, bg);
    y += 36;

    let mut msg = StackStr { buf: [0; 600], len: 0 };
    let _ = write!(msg, "{}", info);
    // The message, a line of its own to a line of the screen (a fault's registers come as
    // lines), and a line too long for the screen carried on below.
    let cols = ((fb.w - 80) / Tall::T20.wide()).max(20);
    for line in msg.buf[..msg.len].split(|b| *b == b'\n') {
        for chunk in line.chunks(cols) {
            fb.text(40, y, chunk, Tall::T20, true, white, bg);
            y += 26;
        }
    }
    y += 16;
    fb.text(40, y, b"Last log lines:", Tall::T16, true, dim, bg);
    y += 24;
    let max_lines = (fb.h.saturating_sub(y + 20)) / 18;
    if let Some(log) = crate::serial::LOG.try_lock() {
        log.last_lines(max_lines, |line| {
            fb.text(40, y, line, Tall::T16, false, white, bg);
            y += 18;
        });
    }
}
