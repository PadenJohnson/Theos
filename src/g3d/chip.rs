//! What the 3D stage hands to a graphics chip, on a computer whose chip Theos draws with:
//! the things of a picture as triangles already on the screen, in the order the scene put
//! them, with all the chip needs to fill them in.
//!
//! The chip is given no shader of the stage's: it multiplies a picture by a place in a
//! second one and tests depth, and that is enough for most of what a scene is made of.
//!
//! - **A solid thing** is its picture (or white) times the *light picture*: 64 pixels wide,
//!   a row for each look in the scene, holding the thing's colour from black to full. The
//!   light the stage works out at each corner says how far along the row a pixel looks; the
//!   row's opacity is the lamp's share of that light, which the stage's shadows go by.
//! - **Its highlight** is a second pass over the same triangles: white times a row from
//!   black to white, added where the same surface is.
//! - **See-through things and labels** are the same, laid over what's there by their
//!   opacity (or added, for a lamp's light), remembering no depth.
//! - **A shadow on the table** is the thing flattened along the light, black laid over by the
//!   shadow's darkness, each pixel once: the chip keeps a mark a pixel for that.
//!
//! What the chip can't do (chrome, a scene's own shader, a picture with smaller copies)
//! the processor draws as before, after the picture so far is brought back from the chip;
//! if more follows for the chip, the picture goes back to it. Each such hand-over costs a
//! copy of the picture and its depths, so scenes without them gain the most.
//!
//! Free of the kernel, like the rest of the 3D core: whoever has a chip gives the four calls
//! (`set_hooks`); the kernel's are `intelrender`'s (Intel's Ivy Bridge), reached from an app
//! through `call::RENDER3D`.

use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicPtr, Ordering::Relaxed};

use super::Texture;

/// Floats a corner: its place x, y (pixels) and z (0 near to 1 far); the picture's
/// coordinates times q, and q (one over the corner's distance); the light picture's, times q,
/// and q; the highlight's place in the light picture, times q, and q.
pub const CORNER: usize = 12;
/// The light picture: this wide, this many rows (looks) at most in one job.
pub const LIGHT_W: usize = 64;
pub const LIGHT_ROWS: usize = 256;
/// Words a part (a draw) is described in: the picture's number (0: white), how (below), the
/// shadow's number (0: none; else 1 to 255), its first corner number's place, how many
/// corner numbers, what's added to each, and two left 0.
pub const PART: usize = 8;

/// A part's second word.
pub mod how {
    /// The picture is looked up between its pixels (else at the nearest), and repeats.
    pub const LINEAR: u32 = 1;
    pub const REPEAT: u32 = 2;
    /// How its colours meet what's there (bits 4 to 7): they replace it; are laid over by
    /// their opacity; are added; are added by their opacity; are laid over and the top byte
    /// becomes 0 (a shadow). Only `COPY` and `SHADE` write the top byte.
    pub const COPY: u32 = 0 << 4;
    pub const OVER: u32 = 1 << 4;
    pub const ADD: u32 = 2 << 4;
    pub const ADD_OVER: u32 = 3 << 4;
    pub const SHADE: u32 = 4 << 4;
    pub const MIX: u32 = 15 << 4;
    /// How it uses depth (bits 8 to 11): seen where nothing nearer is, and remembered; seen
    /// there, not remembered; seen only where strictly nearer, not remembered; seen only
    /// where exactly what's there is.
    pub const SOLID: u32 = 0 << 8;
    pub const SEEN: u32 = 1 << 8;
    pub const NEARER: u32 = 2 << 8;
    pub const SAME: u32 = 3 << 8;
    pub const DEPTH: u32 = 15 << 8;
    /// Nothing is drawn where the result is clear (a solid thing whose picture has holes).
    pub const CUTOUT: u32 = 1 << 12;
    /// The highlights' pass: white, the light's place taken from the corner's last three.
    pub const HIGHLIGHT: u32 = 1 << 13;
    /// Not a draw: everything so far is behind what comes next (the depths start again).
    pub const BEHIND: u32 = 1 << 14;
}

/// What a job does besides drawing its parts, in this order: the picture so far taken from
/// the processor's copy, the depths taken from it or all set far, the shadows' marks
/// forgotten; then the parts; then the picture and the depths brought back.
pub mod flag {
    pub const COLOUR_UP: u32 = 1;
    pub const DEPTH_UP: u32 = 2;
    pub const DEPTH_CLEAR: u32 = 4;
    pub const MARKS_CLEAR: u32 = 8;
    pub const COLOUR_DOWN: u32 = 16;
    pub const DEPTH_DOWN: u32 = 32;
}

/// What the chip does (`Hooks::can`).
pub mod can {
    pub const SCENES: u32 = 1;
    /// Shadows on a table (a mark a pixel).
    pub const MARKS: u32 = 2;
    /// Solid things whose pictures have holes (nothing drawn where the picture is clear).
    pub const HOLES: u32 = 4;
}

/// The most one job may hold, and the largest picture (a side).
pub const MOST_CORNERS: usize = 400_000;
pub const MOST_INDICES: usize = 1_800_000;
pub const MOST_PARTS: usize = 2000;
pub const MOST_SIDE: usize = 4096;
/// The most pictures kept on the chip for one stage, and their pixels together.
const MOST_PICTURES: usize = 96;
const MOST_PIXELS: usize = 24 << 20;

/// The chip's four calls.
pub struct Hooks {
    /// What it does now (`can`); 0: nothing (then nothing else is called).
    pub can: fn() -> u32,
    /// Picture `id` (not 0) is these pixels from now on. False: it has no room.
    pub picture: fn(id: u32, w: usize, h: usize, px: &[u32]) -> bool,
    pub forget: fn(id: u32),
    /// A job: `flags` (`flag`), the processor's picture and depths (`w` x `h`), the light
    /// picture (`LIGHT_W` x `LIGHT_ROWS`), the corners (`CORNER` floats each), the corner
    /// numbers and the parts (`PART` words each). False: it couldn't (and won't again).
    #[allow(clippy::type_complexity)]
    pub scene: fn(w: usize, h: usize, flags: u32, colour: &mut [u32], depth: &mut [f32], light: &[u32], corners: &[f32], indices: &[u32], parts: &[u32]) -> bool,
}

static HOOKS: AtomicPtr<Hooks> = AtomicPtr::new(core::ptr::null_mut());

/// The chip to draw with from now on (once, at start-up).
pub fn set_hooks(h: &'static Hooks) {
    HOOKS.store(h as *const Hooks as *mut Hooks, Relaxed);
}

pub fn hooks() -> Option<&'static Hooks> {
    let p = HOOKS.load(Relaxed);
    // SAFETY: only ever set from a `&'static Hooks`.
    if p.is_null() { None } else { Some(unsafe { &*p }) }
}

/// What the chip does now.
pub fn able() -> u32 {
    hooks().map_or(0, |h| (h.can)())
}

/// Where the latest picture is: the processor's memory, the chip's, or both.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Colour {
    Here,
    There,
    Both,
}

/// And the depths: all far and nobody has set them yet; the processor's are set all far;
/// the processor's are the latest; the chip's; both.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Deep {
    Far,
    HereFar,
    Here,
    There,
    Both,
}

/// What a row of the light picture's opacity is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Opacity {
    /// The lamp's share of the light at each brightness, for a thing with this much light
    /// from all round and this much of its own.
    Share { ambient: f32, glow: f32 },
    /// The same all along.
    Plain(f32),
}

/// A picture the chip was given.
struct Pic {
    ptr: usize,
    w: usize,
    h: usize,
    id: u32,
    mark: u64,
    holes: bool,
    /// The stage's picture number it was last looked at in, and last used in.
    looked: u32,
    used: u32,
}

struct Shared<T>(*mut T);
unsafe impl<T> Sync for Shared<T> {}

/// A number that changes when any pixel does, and whether any pixel is clear.
fn mark_of(px: &[u32]) -> (u64, bool) {
    const CHUNK: usize = 1 << 15;
    let n = px.len().div_ceil(CHUNK);
    let mut parts = vec![(0u64, false); n];
    let out = Shared(parts.as_mut_ptr());
    crate::math::par::run(n, &|c| {
        let out = &out;
        let mut h = 0x9E37_79B9_7F4A_7C15u64 ^ c as u64;
        let mut holes = false;
        for &p in &px[c * CHUNK..((c + 1) * CHUNK).min(px.len())] {
            h = (h ^ p as u64).wrapping_mul(0x0000_0100_0000_01B3);
            h ^= h >> 29;
            holes |= p >> 24 <= 1;
        }
        // SAFETY: each chunk writes its own place.
        unsafe { out.0.add(c).write((h, holes)) };
    });
    parts.iter().fold((px.len() as u64, false), |(h, holes), &(p, q)| ((h ^ p).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(17), holes | q))
}

/// The things waiting to go to the chip, and what the chip holds for this stage.
pub struct Queue {
    pub corners: Vec<f32>,
    pub indices: Vec<u32>,
    pub parts: Vec<u32>,
    light: Vec<u32>,
    rows: Vec<(u32, Opacity)>,
    pictures: Vec<Pic>,
    next_id: u32,
    pub colour: Colour,
    pub depth: Deep,
    marks_stale: bool,
    mark: u32,
    picture_no: u32,
}

impl Queue {
    pub fn new() -> Queue {
        Queue { corners: Vec::new(), indices: Vec::new(), parts: Vec::new(), light: Vec::new(), rows: Vec::new(), pictures: Vec::new(), next_id: 1, colour: Colour::Here, depth: Deep::Far, marks_stale: true, mark: 0, picture_no: 0 }
    }

    /// A new picture of the stage's: nothing waits, nothing is on the chip yet.
    pub fn begin(&mut self) {
        self.corners.clear();
        self.indices.clear();
        self.parts.clear();
        self.rows.clear();
        self.colour = Colour::Here;
        self.depth = Deep::Far;
        self.marks_stale = true;
        self.mark = 0;
        self.picture_no = self.picture_no.wrapping_add(1);
        // Pictures no scene has used for a while are let go.
        if self.picture_no % 256 == 0 {
            if let Some(h) = hooks() {
                let now = self.picture_no;
                self.pictures.retain(|p| {
                    let keep = now.wrapping_sub(p.used) < 600;
                    if !keep {
                        (h.forget)(p.id);
                    }
                    keep
                });
            }
        }
    }

    /// Everything the chip holds for this stage is let go.
    pub fn forget(&mut self) {
        if let Some(h) = hooks() {
            for p in self.pictures.drain(..) {
                (h.forget)(p.id);
            }
        }
        self.pictures.clear();
    }

    pub fn waiting(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Whether this much more fits in the job that's waiting.
    pub fn fits(&self, corners: usize, indices: usize, parts: usize, rows: usize) -> bool {
        self.corners.len() / CORNER + corners <= MOST_CORNERS && self.indices.len() + indices <= MOST_INDICES && self.parts.len() / PART + parts <= MOST_PARTS && self.rows.len().max(1) + rows <= LIGHT_ROWS
    }

    /// The row of the light picture for a look (`colour` 0xRRGGBB): its number. The first
    /// row is always white and opaque. (Whoever asks has seen that it `fits`.)
    pub fn row(&mut self, colour: u32, opacity: Opacity) -> u32 {
        if self.rows.is_empty() {
            self.light.resize(LIGHT_W * LIGHT_ROWS, 0);
            self.rows.push((0xFF_FFFF, Opacity::Plain(1.0)));
            self.fill_row(0);
        }
        let colour = colour & 0xFF_FFFF;
        if let Some(k) = self.rows.iter().position(|r| *r == (colour, opacity)) {
            return k as u32;
        }
        self.rows.push((colour, opacity));
        self.fill_row(self.rows.len() - 1);
        self.rows.len() as u32 - 1
    }

    fn fill_row(&mut self, k: usize) {
        let (colour, opacity) = self.rows[k];
        let c = [(colour >> 16) & 255, (colour >> 8) & 255, colour & 255];
        for (i, p) in self.light[k * LIGHT_W..(k + 1) * LIGHT_W].iter_mut().enumerate() {
            let l = i as f32 / (LIGHT_W - 1) as f32;
            let a = match opacity {
                Opacity::Plain(a) => a,
                Opacity::Share { ambient, glow } => {
                    let base = ambient + (1.0 - ambient) * glow;
                    ((l - base) * (1.0 - glow) / l.max(1e-3)).clamp(0.0, 1.0)
                }
            };
            let part = |v: u32| (v as f32 * l + 0.5) as u32;
            *p = ((a.clamp(0.0, 1.0) * 255.0 + 0.5) as u32) << 24 | part(c[0]) << 16 | part(c[1]) << 8 | part(c[2]);
        }
    }

    /// Where brightness `l` (0 to 1) is along a row, and where row `k` is down the picture.
    #[inline(always)]
    pub fn along(l: f32) -> f32 {
        (0.5 + l.clamp(0.0, 1.0) * (LIGHT_W - 1) as f32) / LIGHT_W as f32
    }
    #[inline(always)]
    pub fn down(k: u32) -> f32 {
        (k as f32 + 0.5) / LIGHT_ROWS as f32
    }

    /// The chip's number for a picture (given to it now if it's new or has changed), and
    /// whether it has clear pixels. None: the chip can't have it.
    pub fn picture(&mut self, t: &Texture) -> Option<(u32, bool)> {
        let h = hooks()?;
        if t.w == 0 || t.h == 0 || t.w > MOST_SIDE || t.h > MOST_SIDE || t.px.len() < t.w * t.h {
            return None;
        }
        let ptr = t.px.as_ptr() as usize;
        let now = self.picture_no;
        if let Some(p) = self.pictures.iter_mut().find(|p| p.ptr == ptr && p.w == t.w && p.h == t.h) {
            p.used = now;
            // (Looked at once a picture of the stage's: it may have been drawn on.)
            if p.looked != now {
                p.looked = now;
                let (mark, holes) = mark_of(&t.px[..t.w * t.h]);
                if mark != p.mark {
                    if !(h.picture)(p.id, t.w, t.h, &t.px[..t.w * t.h]) {
                        return None;
                    }
                    (p.mark, p.holes) = (mark, holes);
                }
            }
            return Some((p.id, p.holes));
        }
        // New: room made for it first, the ones longest unused going.
        let pixels = |list: &Vec<Pic>| list.iter().map(|p| p.w * p.h).sum::<usize>();
        while !self.pictures.is_empty() && (self.pictures.len() >= MOST_PICTURES || pixels(&self.pictures) + t.w * t.h > MOST_PIXELS) {
            let oldest = (0..self.pictures.len()).min_by_key(|&k| self.pictures[k].used)?;
            if self.pictures[oldest].used == now {
                return None;
            }
            (h.forget)(self.pictures.swap_remove(oldest).id);
        }
        if t.w * t.h > MOST_PIXELS {
            return None;
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let (mark, holes) = mark_of(&t.px[..t.w * t.h]);
        if !(h.picture)(id, t.w, t.h, &t.px[..t.w * t.h]) {
            return None;
        }
        self.pictures.push(Pic { ptr, w: t.w, h: t.h, id, mark, holes, looked: now, used: now });
        Some((id, holes))
    }

    /// A part added to the job that's waiting: `count` corner numbers from `first`, each
    /// added to `base`.
    pub fn part(&mut self, picture: u32, how: u32, mark: u32, first: usize, count: usize, base: usize) {
        if count >= 3 {
            self.parts.extend_from_slice(&[picture, how, mark, first as u32, count as u32, base as u32, 0, 0]);
        }
    }

    /// Everything so far is behind what comes next.
    pub fn behind(&mut self) {
        if self.waiting() {
            self.parts.extend_from_slice(&[0, how::BEHIND, 0, 0, 0, 0, 0, 0]);
        } else {
            self.depth = Deep::Far;
        }
    }

    /// The next shadow's number (1 to 255). None: the job that's waiting must go first (the
    /// numbers have run out: `marks_again`).
    pub fn next_mark(&mut self) -> Option<u32> {
        if self.mark >= 255 {
            return None;
        }
        self.mark += 1;
        Some(self.mark)
    }

    /// After the waiting job has gone: the marks are forgotten and the numbers start again.
    pub fn marks_again(&mut self) {
        self.marks_stale = true;
        self.mark = 0;
    }

    /// The job that's waiting given to the chip (with nothing waiting: only what's asked
    /// brought back). `colour`, `depth`: the processor's copies, which the chip's are made
    /// from first where the processor's are the latest, and which get the result if
    /// `want_colour` and `want_depth` say. False: the chip couldn't.
    pub fn run(&mut self, w: usize, h: usize, colour: &mut [u32], depth: &mut [f32], want_colour: bool, want_depth: bool) -> bool {
        let Some(hk) = hooks() else { return false };
        let waiting = self.waiting();
        let want_colour = want_colour && (waiting || self.colour == Colour::There);
        let want_depth = want_depth && (waiting || self.depth == Deep::There);
        if !waiting && !want_colour && !want_depth {
            return true;
        }
        let mut flags = 0;
        if waiting {
            if self.colour == Colour::Here {
                flags |= flag::COLOUR_UP;
            }
            flags |= match self.depth {
                Deep::Far | Deep::HereFar => flag::DEPTH_CLEAR,
                Deep::Here => flag::DEPTH_UP,
                Deep::There | Deep::Both => 0,
            };
            if self.marks_stale {
                flags |= flag::MARKS_CLEAR;
            }
        }
        if want_colour {
            flags |= flag::COLOUR_DOWN;
        }
        if want_depth {
            flags |= flag::DEPTH_DOWN;
        }
        if self.light.is_empty() {
            self.light.resize(LIGHT_W * LIGHT_ROWS, 0);
        }
        let ok = (hk.scene)(w, h, flags, colour, depth, &self.light, &self.corners, &self.indices, &self.parts);
        if waiting {
            self.marks_stale = false;
            self.colour = Colour::There;
            self.depth = Deep::There;
        }
        self.corners.clear();
        self.indices.clear();
        self.parts.clear();
        self.rows.clear();
        if want_colour {
            self.colour = Colour::Both;
        }
        if want_depth {
            self.depth = Deep::Both;
        }
        ok
    }
}
