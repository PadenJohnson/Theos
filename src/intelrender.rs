//! The graphics chip's render engine on Intel Ivy Bridge: textured, scaled, blended
//! rectangles (what a compositor is made of) and depth-tested, textured triangles (3D).
//!
//! The render engine runs the chip's 3D pipeline. Theos gives it, for each job, the whole
//! state the way the X driver's "UXA" composite code does for this chip (xf86-video-intel's
//! src/uxa/i965_render.c and i965_3d.c, MIT licence): every stage but the pixel shader
//! bypassed (the corners come already in screen coordinates), the pixel shader one of that
//! driver's small pre-assembled programs (below), the picture and its samplers, how to blend,
//! and for 3D a depth buffer.
//!
//! - `rects`: rectangles of one picture drawn into another, at any scale (nearest or
//!   bilinear), copied or laid over by their transparency. The desktop goes on the screen
//!   this way when it's shown at another size than it's drawn at.
//! - `triangles`: corners with a depth and picture coordinates divided through by their
//!   distance (so the picture is right in perspective), optionally times a brightness looked
//!   up in a second picture (the light worked out at the corners): hidden surfaces by the
//!   depth buffer.
//!
//! Tried at start-up, like the other engines: a copy that must be exact, a blend and an
//! enlargement that must be right to a step or two of 255, triangles whose picture, depth
//! order and brightness must be as worked out by hand. Only what passes is used (it's granted
//! as `Can::Rects` and `Can::Triangles`); a job that doesn't finish stops the engine and takes
//! both back (`intelgt`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sync::Mutex;

use crate::intelgt::{self, Can, Engine, Mem, MI_BATCH_BUFFER_END, MI_NOOP};

// The pixel shader programs (the X driver's, with its licence), the commands' numbers and
// the pictures' descriptions are with the scene's commands, which need them too.
use crate::intel3d::kernels::*;
use crate::intel3d::{
    BINDING_TABLE_POINTERS_DS, BINDING_TABLE_POINTERS_GS, BINDING_TABLE_POINTERS_HS, BINDING_TABLE_POINTERS_PS, BLEND_STATE_POINTERS, CC_STATE_POINTERS, CLEAR_PARAMS, CLIP, CONSTANT_DS, CONSTANT_GS, CONSTANT_HS, CONSTANT_PS,
    CONSTANT_VS, DEPTH_BUFFER, DEPTH_STENCIL_STATE_POINTERS, DRAWING_RECTANGLE, DS, GS, HIER_DEPTH_BUFFER, HS, INDEX_BUFFER, MULTISAMPLE, PIPELINE_SELECT, PIPE_CONTROL, PRIMITIVE, PS, PUSH_CONSTANT_ALLOC_PS, R32G32B32_FLOAT, R32G32_FLOAT,
    SAMPLER_STATE_POINTERS_PS, SAMPLE_MASK, SBE, SF, STATE_BASE_ADDRESS, STATE_SIP, STENCIL_BUFFER, STREAMOUT, TE, URB_DS, URB_GS, URB_HS, URB_VS, VERTEX_BUFFERS, VERTEX_ELEMENTS, VIEWPORT_POINTERS_CC, VIEWPORT_POINTERS_SF_CL, VS, WM,
};
pub use crate::intel3d::{Filter, Format, Surf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Blend {
    /// The source replaces what's there.
    Copy,
    /// Laid over by the source's opacity.
    Over,
    /// Added to what's there.
    Add,
}

/// A depth buffer (32-bit float, in the chip's own tiled layout, which it insists on).
pub struct Depth {
    mem: Mem,
    pub w: u32,
    pub h: u32,
    pitch: u32,
}

impl Depth {
    pub fn new(w: u32, h: u32) -> Option<Depth> {
        let pitch = (w * 4).next_multiple_of(128);
        let rows = h.next_multiple_of(32);
        Some(Depth { mem: Mem::new((pitch * rows) as usize)?, w, h, pitch })
    }
    /// Everything as far away as can be (every pixel the same, so the layout doesn't matter).
    pub fn clear(&mut self) {
        self.mem.words_mut().fill(1.0f32.to_bits());
    }
}

/// How a `triangles` job uses the depth buffer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DepthUse {
    /// Nearer than what's there is drawn and remembered.
    Less,
    /// Only where exactly what's there is (a second pass over the same triangles), nothing
    /// remembered.
    Equal,
}

/// The buffers one job in flight uses.
struct Set {
    state: Mem,
    batch: Mem,
    verts: Mem,
    indices: Mem,
    job: Option<u32>,
}

struct Render {
    _programs: Mem,
    /// The programs' addresses: plain coordinates; perspective; perspective times a mask;
    /// and a scene's (perspective times a coloured mask).
    affine: u32,
    projective: u32,
    lit: u32,
    scene: u32,
    /// One white pixel (what a thing without a picture shows).
    white: Mem,
    sets: Vec<Set>,
    which: usize,
}

/// The engine this drives.
const RCS: Engine = Engine::Render;

static RENDER: Mutex<Option<Render>> = Mutex::new(None);

/// State objects written one after another into a set's state memory (each at a 64-byte
/// boundary): the address of each.
struct States<'a> {
    mem: &'a mut Mem,
    used: usize,
}

impl States<'_> {
    fn put(&mut self, words: &[u32]) -> u32 {
        let at = self.used.next_multiple_of(64);
        self.mem.words_mut()[at / 4..at / 4 + words.len()].copy_from_slice(words);
        self.used = at + words.len() * 4;
        self.mem.gtt() + at as u32
    }
    /// A surface's state (render target or picture): 8 words.
    fn surface(&mut self, s: &Surf) -> u32 {
        self.put(&[1 << 29 | (s.format as u32) << 18, s.gtt, (s.h - 1) << 16 | (s.w - 1), s.pitch - 1, 0, 0, 0, 0])
    }
}

/// What one draw needs said about it.
struct Draw<'a> {
    dst: &'a Surf,
    depth: Option<(&'a Depth, DepthUse)>,
    src: &'a Surf,
    mask: Option<&'a Surf>,
    filter: Filter,
    blend: Blend,
    /// Floats a corner, corners, and whether they're triangles (else rectangles, three
    /// corners each).
    stride: u32,
    count: u32,
    triangles: bool,
}

impl Render {
    fn new() -> Option<Render> {
        // The programs, each at a 64-byte boundary.
        let mut programs = Mem::new(4096)?;
        let mut used = 0usize;
        let mut add = |parts: &[&[[u32; 4]]]| -> u32 {
            let at = used.next_multiple_of(64);
            let mut k = at / 4;
            for p in parts {
                for ins in p.iter() {
                    programs.words_mut()[k..k + 4].copy_from_slice(ins);
                    k += 4;
                }
            }
            used = k * 4;
            at as u32
        };
        let affine = add(&[&SRC_AFFINE, &SRC_SAMPLE_ARGB, &WRITE]);
        let projective = add(&[&SRC_PROJECTIVE, &SRC_SAMPLE_ARGB, &WRITE]);
        let lit = add(&[&SRC_PROJECTIVE, &SRC_SAMPLE_ARGB, &MASK_PROJECTIVE, &MASK_SAMPLE_A, &NOCA, &WRITE]);
        let scene = add(&SCENE);
        let base = programs.gtt();
        let mut white = Mem::new(4096)?;
        white.words_mut()[0] = 0xFFFF_FFFF;
        let mut sets = Vec::new();
        for _ in 0..2 {
            sets.push(Set { state: Mem::new(8192)?, batch: Mem::new(8192)?, verts: Mem::new(64 * 1024)?, indices: Mem::new(64 * 1024)?, job: None });
        }
        Some(Render { _programs: programs, affine: base + affine, projective: base + projective, lit: base + lit, scene: base + scene, white, sets, which: 0 })
    }

    /// One draw as a job: the states, the corners and the commands written into the next set
    /// of buffers (its last job waited for first), and run.
    fn draw(&mut self, d: &Draw, corners: &[f32], indices: Option<&[u32]>) -> Option<u32> {
        let k = self.which;
        self.which ^= 1;
        if let Some(j) = self.sets[k].job.take() {
            if !RCS.wait(j) {
                return None;
            }
        }
        let bytes = corners.len() * 4;
        if bytes > self.sets[k].verts.len() {
            self.sets[k].verts = Mem::new(bytes.next_power_of_two())?;
        }
        let set = &mut self.sets[k];
        for (w, f) in set.verts.words_mut().iter_mut().zip(corners) {
            *w = f.to_bits();
        }
        let verts = set.verts.gtt();
        // Corners named by number (each used by several triangles), if so.
        if let Some(ix) = indices {
            if ix.len() * 4 > set.indices.len() {
                set.indices = Mem::new((ix.len() * 4).next_power_of_two())?;
            }
            set.indices.words_mut()[..ix.len()].copy_from_slice(ix);
        }
        let index_at = set.indices.gtt();
        let surface_base = set.state.gtt();
        let mut st = States { mem: &mut set.state, used: 0 };
        // The binding table first (at the surface base), then what it points at: where to
        // draw, the picture, the mask.
        st.used = 64;
        let dst = st.surface(d.dst) - surface_base;
        let src = st.surface(d.src) - surface_base;
        let mask = d.mask.map(|m| st.surface(m) - surface_base).unwrap_or(0);
        st.mem.words_mut()[..3].copy_from_slice(&[dst, src, mask]);
        // Samplers (the picture's, then the mask's: always bilinear, clamped), their border
        // colour (unused: nothing samples past an edge unclamped).
        let border = st.put(&[0; 16]);
        let (f, wrap) = match d.filter {
            Filter::Nearest => (0, 2),
            Filter::Linear => (1, 2),
            Filter::LinearRepeat => (1, 0),
        };
        let sampler = |f: u32, wrap: u32| [1 << 29 | 1 << 28 | f << 17 | f << 14, 0, border, wrap << 6 | wrap << 3 | wrap];
        let s0 = sampler(f, wrap);
        let s1 = sampler(1, 2);
        let samplers = st.put(&[s0[0], s0[1], s0[2], s0[3], s1[0], s1[1], s1[2], s1[3]]);
        // Blending: off, by the source's opacity, or added.
        let blend = st.put(&[
            match d.blend {
                Blend::Copy => 0,
                Blend::Over => 1 << 31 | 3 << 5 | 0x13 | 3 << 20 | 0x13 << 15,
                Blend::Add => 1 << 31 | 1 << 5 | 1 | 1 << 20 | 1 << 15,
            },
            3,
        ]);
        let cc = st.put(&[0, 0, 1.0f32.to_bits(), 0.0f32.to_bits(), 1.0f32.to_bits(), 1.0f32.to_bits()]);
        // Depth: tested (and written) or not at all.
        let ds = st.put(&[
            0,
            0,
            match d.depth {
                Some((_, DepthUse::Less)) => 1 << 31 | 2 << 27 | 1 << 26,
                Some((_, DepthUse::Equal)) => 1 << 31 | 3 << 27,
                None => 0,
            },
        ]);
        let viewport = match d.depth {
            Some(_) => st.put(&[0.0f32.to_bits(), 1.0f32.to_bits()]),
            None => st.put(&[(-1.0e35f32).to_bits(), 1.0e35f32.to_bits()]),
        };
        let has_mask = d.mask.is_some();
        let program = match (d.triangles, has_mask) {
            (false, _) => self.affine,
            (true, false) => self.projective,
            (true, true) => self.lit,
        };
        let mut c: Vec<u32> = Vec::with_capacity(160);
        // What never changes: the 3D pipeline, one sample a pixel.
        c.extend_from_slice(&[PIPE_CONTROL | (4 - 2), 1 << 12 | 1 << 11 | 1, 0, 0]);
        c.push(PIPELINE_SELECT);
        c.extend_from_slice(&[MULTISAMPLE | (4 - 2), 0, 0, 0]);
        c.extend_from_slice(&[SAMPLE_MASK, 1]);
        c.extend_from_slice(&[STATE_SIP, 0]);
        // Where states are: addresses as they are, but for the surfaces (from this set's).
        c.extend_from_slice(&[STATE_BASE_ADDRESS | (10 - 2), 1, surface_base | 1, 1, 1, 1, 1, 1, 1, 1]);
        c.extend_from_slice(&[VIEWPORT_POINTERS_CC, viewport, VIEWPORT_POINTERS_SF_CL, 0]);
        // The buffer between the stages: 8 KiB of constants for the pixel shader (unused),
        // then 32 entries for corners.
        c.extend_from_slice(&[PUSH_CONSTANT_ALLOC_PS, 8]);
        c.extend_from_slice(&[URB_VS, 32 | (2 - 1) << 16 | 1 << 25, URB_GS, 1 << 25, URB_HS, 2 << 25, URB_DS, 2 << 25]);
        // The stages not used: geometry, hull, tessellation, domain, stream output.
        c.extend_from_slice(&[CONSTANT_GS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[GS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[BINDING_TABLE_POINTERS_GS, 0]);
        c.extend_from_slice(&[CONSTANT_HS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[HS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[BINDING_TABLE_POINTERS_HS, 0]);
        c.extend_from_slice(&[TE | (4 - 2), 0, 0, 0]);
        c.extend_from_slice(&[CONSTANT_DS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[DS | (6 - 2), 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[BINDING_TABLE_POINTERS_DS, 0]);
        c.extend_from_slice(&[STREAMOUT | (3 - 2), 0, 0]);
        // The depth buffer (32-bit float; written only by the pass that remembers).
        match d.depth {
            Some((z, how)) => {
                c.extend_from_slice(&[DEPTH_BUFFER | (7 - 2), 1 << 29 | ((how == DepthUse::Less) as u32) << 28 | 1 << 18 | (z.pitch - 1), z.mem.gtt(), (z.h - 1) << 18 | (z.w - 1) << 4, 0, 0, 0]);
                c.extend_from_slice(&[STENCIL_BUFFER | (3 - 2), 0, 0]);
                c.extend_from_slice(&[HIER_DEPTH_BUFFER | (3 - 2), 0, 0]);
                c.extend_from_slice(&[CLEAR_PARAMS | (3 - 2), 0, 0]);
            }
            None => {
                c.extend_from_slice(&[DEPTH_BUFFER | (7 - 2), 7 << 29 | 1 << 18, 0, 0, 0, 0, 0]);
                c.extend_from_slice(&[CLEAR_PARAMS | (3 - 2), 0, 0]);
            }
        }
        // No constants; no vertex shader (the corners pass as they are); no clipping.
        c.extend_from_slice(&[CONSTANT_PS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[CONSTANT_VS | (7 - 2), 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[VS | (6 - 2), 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[CLIP | (4 - 2), 0, 0, 0]);
        c.extend_from_slice(&[BLEND_STATE_POINTERS, blend | 1, CC_STATE_POINTERS, cc | 1, DEPTH_STENCIL_STATE_POINTERS, ds | 1]);
        c.extend_from_slice(&[SAMPLER_STATE_POINTERS_PS, samplers]);
        // What the pixel shader is handed from each corner: one or two sets of coordinates,
        // read after the corner's header and position.
        let outputs = if has_mask { 2 } else { 1 };
        c.extend_from_slice(&[SBE | (14 - 2), outputs << 22 | 1 << 11 | 1 << 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        c.extend_from_slice(&[SF | (7 - 2), if d.depth.is_some() { 1 << 12 } else { 0 }, 1 << 29, 2 << 25, 0, 0, 0]);
        c.extend_from_slice(&[WM | (3 - 2), 1 << 29 | 1 << 11, 0]);
        c.extend_from_slice(&[PS | (8 - 2), program, 1 << 27 | (if has_mask { 3 } else { 2 }) << 18, 0, (48 - 1) << 24 | 1 << 10 | 1 << 1, 6 << 16, 0, 0]);
        c.extend_from_slice(&[BINDING_TABLE_POINTERS_PS, 0]);
        c.extend_from_slice(&[DRAWING_RECTANGLE | (4 - 2), 0, (d.dst.h - 1) << 16 | (d.dst.w - 1), 0]);
        // A corner in the buffer: its place (x, y and for triangles z), then each set of
        // picture coordinates (two numbers, or three with the divisor). Before them in what
        // the pipeline carries: a header of zeros.
        let src_of = 1u32 << 28 | 1 << 24;
        let (zeros, one_one) = (2u32 << 28 | 2 << 24 | 2 << 20 | 2 << 16, 3u32 << 20 | 3 << 16);
        let valid = 1u32 << 25;
        if d.triangles {
            let three = src_of | 1 << 20 | 3 << 16;
            c.push(VERTEX_ELEMENTS | (2 * (2 + outputs) + 1 - 2));
            c.extend_from_slice(&[valid | R32G32_FLOAT << 16, zeros]);
            c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16, three]);
            c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16 | 12, three]);
            if has_mask {
                c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16 | 24, three]);
            }
        } else {
            c.push(VERTEX_ELEMENTS | (2 * 3 + 1 - 2));
            c.extend_from_slice(&[valid | R32G32_FLOAT << 16, zeros]);
            c.extend_from_slice(&[valid | R32G32_FLOAT << 16, src_of | one_one]);
            c.extend_from_slice(&[valid | R32G32_FLOAT << 16 | 8, src_of | one_one]);
        }
        c.extend_from_slice(&[VERTEX_BUFFERS | (5 - 2), 1 << 14 | d.stride * 4, verts, verts + bytes as u32 - 1, 0]);
        match indices {
            Some(ix) => {
                // (32-bit numbers; the corners looked up by them.)
                c.extend_from_slice(&[INDEX_BUFFER | 2 << 8 | (3 - 2), index_at, index_at + ix.len() as u32 * 4 - 1]);
                c.extend_from_slice(&[PRIMITIVE | (7 - 2), 1 << 8 | 0x04, ix.len() as u32, 0, 1, 0, 0]);
            }
            None => c.extend_from_slice(&[PRIMITIVE | (7 - 2), if d.triangles { 0x04 } else { 0x0F }, d.count, 0, 1, 0, 0]),
        }
        c.push(MI_BATCH_BUFFER_END);
        if c.len() % 2 != 0 {
            c.push(MI_NOOP);
        }
        let set = &mut self.sets[k];
        set.batch.words_mut()[..c.len()].copy_from_slice(&c);
        let job = RCS.run(set.batch.gtt())?;
        set.job = Some(job);
        Some(job)
    }
}

/// Rectangles of `src` drawn into `dst`: each `(dst x0, y0, x1, y1, src x0, y0, x1, y1)` in
/// pixels (the source's may be fractions). The job's number (see `wait`), or None if the
/// render engine isn't working.
pub fn rects(dst: &Surf, src: &Surf, list: &[[f32; 8]], filter: Filter, blend: Blend) -> Option<u32> {
    let mut g = RENDER.lock();
    let r = g.as_mut()?;
    let (sw, sh) = (src.w as f32, src.h as f32);
    let mut corners = Vec::with_capacity(list.len() * 12);
    for q in list {
        // Bottom right, bottom left, top left: place, then picture coordinates from 0 to 1.
        corners.extend_from_slice(&[q[2], q[3], q[6] / sw, q[7] / sh]);
        corners.extend_from_slice(&[q[0], q[3], q[4] / sw, q[7] / sh]);
        corners.extend_from_slice(&[q[0], q[1], q[4] / sw, q[5] / sh]);
    }
    let d = Draw { dst, depth: None, src, mask: None, filter, blend, stride: 4, count: list.len() as u32 * 3, triangles: false };
    let job = r.draw(&d, &corners, None);
    if job.is_none() {
        *g = None;
    }
    job
}

/// Triangles drawn into `dst` with hidden surfaces left out by `depth`. Each corner is x, y
/// (pixels), z (0 near to 1 far), then the picture's coordinates times q, and q (one over
/// the corner's distance: the picture is then right in perspective); with `light`, three
/// more: (brightness x q, q / 2, q), the brightness from 0 to 1 looked up along `light`
/// (opacity from none to full) and multiplied in.
/// With `indices`, each triangle names three of the corners by number (corners shared by
/// several triangles are then given once); without, every three corners are a triangle.
#[allow(clippy::too_many_arguments)]
pub fn triangles(dst: &Surf, depth: (&Depth, DepthUse), picture: &Surf, light: Option<&Surf>, corners: &[f32], indices: Option<&[u32]>, filter: Filter, blend: Blend) -> Option<u32> {
    let mut g = RENDER.lock();
    let r = g.as_mut()?;
    let stride = if light.is_some() { 9 } else { 6 };
    let count = match indices {
        Some(ix) => (ix.len() / 3 * 3) as u32,
        None => (corners.len() / stride / 3 * 3) as u32,
    };
    if count == 0 {
        return Some(0);
    }
    let d = Draw { dst, depth: Some(depth), src: picture, mask: light, filter, blend, stride: stride as u32, count, triangles: true };
    let job = match indices {
        Some(ix) => r.draw(&d, corners, Some(&ix[..count as usize])),
        None => r.draw(&d, &corners[..count as usize * stride], None),
    };
    if job.is_none() {
        *g = None;
    }
    job
}

/// Wait for a job (a second at most). False if it didn't finish: the engine is then stopped.
pub fn wait(job: u32) -> bool {
    RCS.wait(job)
}

// ---- whole scenes (the 3D stage's) ---------------------------------------------------------------

use crate::g3d::chip::{LIGHT_ROWS, LIGHT_W};
use crate::intel3d::{self, Part};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Whether the depths' tiled layout is the swizzled one (found by the start-up test).
static DEPTH_SWIZZLED: AtomicBool = AtomicBool::new(false);

/// The most of the engines' memory one stage's pictures may take.
const PICTURES_MOST: usize = 128 << 20;

/// What one 3D stage is drawn with on the chip: what's drawn into, its depths and the
/// shadows' marks, the light picture, the pictures the stage's things show, and a job's own
/// memory (corners, corner numbers, states, commands).
pub struct Stage3d {
    pub w: u32,
    pub h: u32,
    target: Mem,
    depth: Mem,
    marks: Mem,
    light: Mem,
    pictures: Vec<(u32, Mem, u32, u32)>,
    corners: Mem,
    indices: Mem,
    state: Mem,
    batch: Mem,
}

/// Memory of at least `bytes`, kept if it's already that large.
fn room(m: &mut Mem, bytes: usize) -> bool {
    if m.len() >= bytes {
        return true;
    }
    match Mem::new(bytes.next_power_of_two()) {
        Some(n) => {
            *m = n;
            true
        }
        None => false,
    }
}

impl Stage3d {
    /// For pictures `w` x `h` (see `resize`).
    pub fn new(w: u32, h: u32) -> Option<Stage3d> {
        let mut s = Stage3d {
            w: 0,
            h: 0,
            target: Mem::new(4096)?,
            depth: Mem::new(4096)?,
            marks: Mem::new(4096)?,
            light: Mem::new(LIGHT_W * LIGHT_ROWS * 4)?,
            pictures: Vec::new(),
            corners: Mem::new(64 * 1024)?,
            indices: Mem::new(64 * 1024)?,
            state: Mem::new(16 * 1024)?,
            batch: Mem::new(16 * 1024)?,
        };
        s.resize(w, h).then_some(s)
    }

    /// What's drawn into, its depths and marks made for pictures `w` x `h` (what they held
    /// is gone if that's a change). False: too large or too small for the chip, or no memory.
    pub fn resize(&mut self, w: u32, h: u32) -> bool {
        if (w, h) == (self.w, self.h) {
            return true;
        }
        if !(8..=4096).contains(&w) || !(8..=4096).contains(&h) {
            return false;
        }
        let (dp, dr) = intel3d::depth_layout(w, h);
        let (mp, mr) = intel3d::marks_layout(w, h);
        // (The old ones go first: the engines' memory needn't hold both.)
        (self.w, self.h) = (0, 0);
        for (m, bytes) in [(&mut self.target, (w * h * 4) as usize), (&mut self.depth, (dp * dr) as usize), (&mut self.marks, (mp * mr) as usize)] {
            match Mem::new(4096) {
                Some(small) => *m = small,
                None => return false,
            }
            match Mem::new(bytes) {
                Some(n) => *m = n,
                None => return false,
            }
        }
        (self.w, self.h) = (w, h);
        true
    }

    /// The picture drawn into: rows of `w` pixels.
    pub fn colour(&mut self) -> &mut [u32] {
        let n = (self.w * self.h) as usize;
        &mut self.target.words_mut()[..n]
    }

    /// The light picture: `LIGHT_ROWS` rows of `LIGHT_W` pixels.
    pub fn light(&mut self) -> &mut [u32] {
        &mut self.light.words_mut()[..LIGHT_W * LIGHT_ROWS]
    }

    /// The same as bytes, for copying.
    pub fn colour_bytes(&mut self) -> &mut [u8] {
        let n = (self.w * self.h * 4) as usize;
        &mut self.target.bytes_mut()[..n]
    }
    pub fn light_bytes(&mut self) -> &mut [u8] {
        &mut self.light.bytes_mut()[..LIGHT_W * LIGHT_ROWS * 4]
    }

    /// Everything as far away as can be (every place the same, so the layout doesn't matter).
    pub fn depth_far(&mut self) {
        self.depth.words_mut().fill(1.0f32.to_bits());
    }

    /// No shadow has fallen anywhere.
    pub fn marks_none(&mut self) {
        self.marks.bytes_mut().fill(0);
    }

    /// The depths from rows of floats (as their bits), and back into them.
    pub fn depth_in(&mut self, rows: &[u32]) {
        let (pitch, _) = intel3d::depth_layout(self.w, self.h);
        intel3d::to_tiles(rows, self.w as usize, self.h as usize, self.depth.words_mut(), pitch as usize, DEPTH_SWIZZLED.load(Relaxed));
    }
    pub fn depth_out(&self, rows: &mut [u32]) {
        let (pitch, _) = intel3d::depth_layout(self.w, self.h);
        intel3d::from_tiles(self.depth.words(), pitch as usize, DEPTH_SWIZZLED.load(Relaxed), rows, self.w as usize, self.h as usize);
    }

    /// Room for picture `id`, `w` x `h` (it replaces one of that number): its pixels to fill
    /// in. None: no memory for it, or the stage's pictures would take too much.
    pub fn picture(&mut self, id: u32, w: u32, h: u32) -> Option<&mut [u32]> {
        if id == 0 || !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return None;
        }
        let bytes = (w * h * 4) as usize;
        let k = match self.pictures.iter().position(|p| p.0 == id) {
            Some(k) if self.pictures[k].1.len() >= bytes => {
                (self.pictures[k].2, self.pictures[k].3) = (w, h);
                k
            }
            found => {
                if let Some(k) = found {
                    self.pictures.swap_remove(k);
                }
                let held: usize = self.pictures.iter().map(|p| p.1.len()).sum();
                if self.pictures.len() >= 256 || held + bytes > PICTURES_MOST {
                    return None;
                }
                self.pictures.push((id, Mem::new(bytes)?, w, h));
                self.pictures.len() - 1
            }
        };
        Some(&mut self.pictures[k].1.words_mut()[..(w * h) as usize])
    }

    pub fn forget(&mut self, id: u32) {
        self.pictures.retain(|p| p.0 != id);
    }

    /// Picture `id` as the chip is told of it.
    pub fn surf(&self, id: u32) -> Option<Surf> {
        self.pictures.iter().find(|p| p.0 == id).map(|p| Surf { gtt: p.1.gtt(), w: p.2, h: p.3, pitch: p.2 * 4, format: Format::Bgra })
    }

    /// Room for a job's corners (`floats` of them, as their bits) and corner numbers.
    pub fn corners(&mut self, floats: usize) -> Option<&mut [u32]> {
        room(&mut self.corners, floats * 4).then(|| &mut self.corners.words_mut()[..floats])
    }
    pub fn indices(&mut self, n: usize) -> Option<&mut [u32]> {
        room(&mut self.indices, n * 4).then(|| &mut self.indices.words_mut()[..n])
    }

    /// `parts` drawn, in order, and waited for: their corners (`floats` of them) and corner
    /// numbers (`numbers`) as put in `corners` and `indices`, their pictures from `pictures`.
    /// `marks`: the chip is given the shadows' marks to test and write (else none of the
    /// parts may be a shadow). False: the render engine isn't working (it's stopped then,
    /// and not used again).
    pub fn draw(&mut self, pictures: &[Surf], parts: &[Part], floats: usize, numbers: usize, marks: bool) -> bool {
        if parts.is_empty() {
            return true;
        }
        let mut g = RENDER.lock();
        let Some(r) = g.as_mut() else { return false };
        if !room(&mut self.state, intel3d::state_words(parts.len(), pictures.len()) * 4) || !room(&mut self.batch, intel3d::batch_words(parts.len()) * 4) {
            return false;
        }
        // (The rectangles' and triangles' own jobs use other memory; the engine does one job
        // after another whoever gave it.)
        let to = Surf { gtt: self.target.gtt(), w: self.w, h: self.h, pitch: self.w * 4, format: Format::Bgra };
        let (dp, _) = intel3d::depth_layout(self.w, self.h);
        let (mp, _) = intel3d::marks_layout(self.w, self.h);
        if !marks && parts.iter().any(|p| p.mark != 0) {
            return false;
        }
        let buffers = intel3d::Buffers { depth: self.depth.gtt(), depth_pitch: dp, marks: marks.then(|| (self.marks.gtt(), mp)) };
        let light = Surf { gtt: self.light.gtt(), w: LIGHT_W as u32, h: LIGHT_ROWS as u32, pitch: LIGHT_W as u32 * 4, format: Format::Bgra };
        let white = Surf { gtt: r.white.gtt(), w: 1, h: 1, pitch: 4, format: Format::Bgra };
        let at = intel3d::Places { state: self.state.gtt(), program: r.scene, corners: self.corners.gtt(), corner_bytes: floats as u32 * 4, indices: self.indices.gtt(), index_bytes: numbers as u32 * 4 };
        let (states, commands) = intel3d::scene(&to, &buffers, &light, &white, pictures, parts, &at);
        if states.len() * 4 > self.state.len() || commands.len() * 4 > self.batch.len() {
            return false;
        }
        self.state.words_mut()[..states.len()].copy_from_slice(&states);
        self.batch.words_mut()[..commands.len()].copy_from_slice(&commands);
        intelgt::clock_busy();
        let done = RCS.run(self.batch.gtt()).is_some_and(|job| RCS.wait(job));
        if !done {
            *g = None;
        }
        done
    }
}

// ---- start-up tests -----------------------------------------------------------------------------

fn surf(m: &Mem, w: u32, h: u32, format: Format) -> Surf {
    Surf { gtt: m.gtt(), w, h, pitch: w * if format == Format::A8 { 1 } else { 4 }, format }
}

/// The largest difference between two colours' channels.
fn apart(a: u32, b: u32) -> u32 {
    (0..4).map(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255)).max().unwrap_or(0)
}

/// Rectangles: an exact copy, a blend by opacity, an enlargement with bilinear filtering.
fn test_2d() -> Result<String, String> {
    let n = 64u32;
    let size = (n * n * 4) as usize;
    let (mut a, mut b) = (Mem::new(size).ok_or("no memory")?, Mem::new(size).ok_or("no memory")?);
    // A picture with every pixel different: red by column, green by row, blue by both.
    for (i, p) in a.words_mut()[..(n * n) as usize].iter_mut().enumerate() {
        let (x, y) = (i as u32 % n, i as u32 / n);
        *p = 0xFF00_0000 | (x * 4) << 16 | (y * 4) << 8 | ((x + y) * 2);
    }
    let (sa, sb) = (surf(&a, n, n, Format::Bgra), surf(&b, n, n, Format::Bgra));
    let full = [0.0, 0.0, n as f32, n as f32, 0.0, 0.0, n as f32, n as f32];
    let t0 = crate::cpu::now_us();
    let job = rects(&sb, &sa, &[full], Filter::Nearest, Blend::Copy).ok_or("the copy wasn't taken")?;
    if !wait(job) {
        return Err(String::from("the copy didn't finish"));
    }
    let us = crate::cpu::now_us() - t0;
    let wrong = a.words()[..(n * n) as usize].iter().zip(b.words()).filter(|(p, q)| p != q).count();
    if wrong > 0 {
        let k = a.words().iter().zip(b.words()).position(|(p, q)| p != q).unwrap_or(0);
        return Err(format!("{} of {} copied pixels were wrong (first at {},{}: {:#x} for {:#x})", wrong, n * n, k as u32 % n, k as u32 / n, b.words()[k], a.words()[k]));
    }
    // Half-opaque white over black: mid grey.
    b.words_mut()[..(n * n) as usize].fill(0xFF00_0000);
    a.words_mut()[..(n * n) as usize].fill(0x80FF_FFFF);
    let job = rects(&sb, &sa, &[full], Filter::Nearest, Blend::Over).ok_or("the blend wasn't taken")?;
    if !wait(job) {
        return Err(String::from("the blend didn't finish"));
    }
    let got = b.words()[(n * n / 2 + n / 2) as usize];
    if apart(got & 0xFF_FFFF, 0x80_8080) > 2 {
        return Err(format!("half-opaque white over black gave {:#x}", got));
    }
    // A 2 x 1 picture (black, white) stretched across 64 columns: a ramp. Its middle is mid
    // grey, a quarter of the way a quarter grey; the ends pure.
    a.words_mut()[0] = 0xFF00_0000;
    a.words_mut()[1] = 0xFFFF_FFFF;
    let two = surf(&a, 2, 1, Format::Bgra);
    let job = rects(&sb, &two, &[[0.0, 0.0, n as f32, n as f32, 0.0, 0.0, 2.0, 1.0]], Filter::Linear, Blend::Copy).ok_or("the enlargement wasn't taken")?;
    if !wait(job) {
        return Err(String::from("the enlargement didn't finish"));
    }
    let at = |x: u32| b.words()[(n * 8 + x) as usize] & 0xFF;
    // Column x looks at picture position (x + 0.5) / 32 - 0.5 between the two pixels.
    let want = |x: u32| (((x as f32 + 0.5) / 32.0 - 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    for x in [0, 16, 24, 31, 32, 40, 48, 63] {
        if at(x).abs_diff(want(x)) > 6 {
            return Err(format!("the enlargement's column {} was {} (worked out: {})", x, at(x), want(x)));
        }
    }
    Ok(format!("a copy exact, a blend and an enlargement right; a 64x64 job in {} us", us))
}

/// Triangles: a picture in perspective, nearer over farther whatever the order, brightness
/// multiplied in.
fn test_3d() -> Result<String, String> {
    let n = 64u32;
    let size = (n * n * 4) as usize;
    let (mut tex, mut out) = (Mem::new(size).ok_or("no memory")?, Mem::new(size).ok_or("no memory")?);
    let mut ramp = Mem::new(256).ok_or("no memory")?;
    let mut depth = Depth::new(n, n).ok_or("no memory")?;
    // The picture: four quarters of plain colours (so a pixel well inside a quarter has one
    // answer whatever the filtering).
    const QUARTERS: [u32; 4] = [0xFFC0_2020, 0xFF20_C020, 0xFF20_20C0, 0xFFC0_C020];
    for (i, p) in tex.words_mut()[..(n * n) as usize].iter_mut().enumerate() {
        let (x, y) = (i as u32 % n, i as u32 / n);
        *p = QUARTERS[((y / 32) * 2 + x / 32) as usize];
    }
    for (i, b) in ramp.bytes_mut()[..256].iter_mut().enumerate() {
        *b = i as u8;
    }
    let (st, so, sr) = (surf(&tex, n, n, Format::Bgra), surf(&out, n, n, Format::Bgra), surf(&ramp, 256, 1, Format::A8));
    // A square seen in perspective: its left edge near (q = 1), its right edge twice as far
    // (q = 0.5), filling the target; then a smaller, nearer square of the picture's first
    // quarter over its middle. Corners: x, y, z, s*q, t*q, q.
    let corner = |x: f32, y: f32, z: f32, s: f32, t: f32, q: f32| [x, y, z, s * q, t * q, q];
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32, z: f32, s0: f32, s1: f32, q0: f32, q1: f32| -> Vec<f32> {
        let (a, b, c, d) = (corner(x0, y0, z, s0, 0.0, q0), corner(x1, y0, z, s1, 0.0, q1), corner(x1, y1, z, s1, 1.0, q1), corner(x0, y1, z, s0, 1.0, q0));
        [a, b, c, a, c, d].concat()
    };
    let far = quad(0.0, 0.0, 64.0, 64.0, 0.7, 0.0, 1.0, 1.0, 0.5);
    let near = quad(20.0, 20.0, 44.0, 44.0, 0.3, 0.1, 0.4, 1.0, 1.0);
    let near: Vec<f32> = near.chunks(6).flat_map(|v| [v[0], v[1], v[2], v[3], v[4] * 0.4, v[5]]).collect();
    // What a pixel of the far square shows: across the screen s x q and q go evenly, so
    // s = (x / 64 x 0.5) / (1 - x / 64 x 0.5).
    let far_colour = |x: f32, y: f32| -> u32 {
        let f = x / 64.0;
        let s = (f * 0.5) / (1.0 - f * 0.5);
        QUARTERS[(if y >= 32.0 { 2 } else { 0 }) + if s >= 0.5 { 1 } else { 0 }]
    };
    let mut worst = 0;
    for order in 0..2 {
        out.words_mut()[..(n * n) as usize].fill(0);
        depth.clear();
        for which in if order == 0 { [0, 1] } else { [1, 0] } {
            let job = triangles(&so, (&depth, DepthUse::Less), &st, None, if which == 0 { &far } else { &near }, None, Filter::Nearest, Blend::Copy).ok_or("the triangles weren't taken")?;
            if !wait(job) {
                return Err(String::from("the triangles didn't finish"));
            }
        }
        // Pixels well inside each part.
        for &(x, y) in &[(4u32, 4u32), (10, 50), (30, 10), (38, 56), (56, 8), (60, 40), (26, 26), (32, 32), (40, 40)] {
            let got = out.words()[(y * n + x) as usize] | 0xFF00_0000;
            let inside = (20..44).contains(&x) && (20..44).contains(&y);
            let want = if inside { QUARTERS[0] } else { far_colour(x as f32 + 0.5, y as f32 + 0.5) };
            worst = worst.max(apart(got, want));
            if apart(got, want) > 3 {
                return Err(format!("with the {} square drawn first, pixel {},{} was {:#x} (worked out: {:#x})", if order == 0 { "far" } else { "near" }, x, y, got, want));
            }
        }
    }
    // Brightness: the near square again at half light, over the same depth (a second pass).
    let lit: Vec<f32> = near.chunks(6).flat_map(|v| [v[0], v[1], v[2], v[3], v[4], v[5], 0.5 * v[5], 0.5 * v[5], v[5]]).collect();
    out.words_mut()[..(n * n) as usize].fill(0);
    depth.clear();
    let job = triangles(&so, (&depth, DepthUse::Less), &st, Some(&sr), &lit, None, Filter::Nearest, Blend::Copy).ok_or("the lit triangles weren't taken")?;
    if !wait(job) {
        return Err(String::from("the lit triangles didn't finish"));
    }
    let got = out.words()[(32 * n + 32) as usize] & 0xFF_FFFF;
    let want = 0x60_1010;
    if apart(got, want) > 4 {
        return Err(format!("the picture at half brightness gave {:#x} (worked out: about {:#x})", got, want));
    }
    // The same square from four corners named by number, a second pass over the same depth
    // adding the picture again (a highlight's pass): twice as bright.
    let four: Vec<f32> = [0usize, 1, 2, 5].iter().flat_map(|&k| lit[k * 9..k * 9 + 9].to_vec()).collect();
    let job = triangles(&so, (&depth, DepthUse::Equal), &st, Some(&sr), &four, Some(&[0, 1, 2, 0, 2, 3]), Filter::Nearest, Blend::Add).ok_or("the second pass wasn't taken")?;
    if !wait(job) {
        return Err(String::from("the second pass didn't finish"));
    }
    let got = out.words()[(32 * n + 32) as usize] & 0xFF_FFFF;
    let want = 0xC0_2020;
    if apart(got, want) > 6 {
        return Err(format!("corners by number, added in a second pass over the same depth, gave {:#x} (worked out: about {:#x})", got, want));
    }
    let outside = out.words()[(8 * n + 8) as usize] & 0xFF_FFFF;
    if outside != 0 {
        return Err(format!("the second pass drew outside its triangles ({:#x})", outside));
    }
    Ok(format!("a picture in perspective, nearer over farther in either order, brightness multiplied in (furthest off: {} of 255)", worst))
}

/// What the scenes' test found: what to say, and whether holes in pictures and the shadows'
/// marks came out right (each is done without where it didn't).
struct Scenes {
    said: String,
    holes: bool,
    marks: bool,
}

/// Scenes, as the 3D stage's are made, a step at a time so that what's off is known: a
/// plain square in front of a sloping one (two draws in a job); a picture times a coloured
/// light; its highlight added in a second pass; the depths read back and put back; glass
/// laid over. That much must be right. Then a picture's hole left out, and a shadow in two
/// overlapping pieces: each is granted on its own.
fn test_scene() -> Result<Scenes, String> {
    use crate::g3d::chip::Queue;
    use intel3d::{Depth as Use, Mix, WHITE};
    let (w, h) = (64u32, 48u32);
    let mut s = Stage3d::new(w, h).ok_or("no memory")?;
    // The light picture's rows: orange at three quarters opaque, white, black at half, blue
    // at half.
    for (k, (c, a)) in [([1.0f32, 0.5, 0.25], 0.75f32), ([1.0, 1.0, 1.0], 1.0), ([0.0, 0.0, 0.0], 0.5), ([0.2, 0.4, 0.8], 0.5)].into_iter().enumerate() {
        for (i, p) in s.light()[k * LIGHT_W..(k + 1) * LIGHT_W].iter_mut().enumerate() {
            let l = i as f32 / (LIGHT_W - 1) as f32;
            let part = |v: f32| ((v * l).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
            *p = ((a * 255.0 + 0.5) as u32) << 24 | part(c[0]) << 16 | part(c[1]) << 8 | part(c[2]);
        }
    }
    let lit = |l: f32, row: u32| [Queue::along(l), Queue::down(row)];
    // A picture of four plain quarters, the last a hole.
    const QUARTERS: [u32; 4] = [0xFFC0_8040, 0xFF40_C080, 0xFF80_40C0, 0x0000_0000];
    for (i, p) in s.picture(1, 16, 16).ok_or("no memory")?.iter_mut().enumerate() {
        *p = QUARTERS[(i / 16 / 8) * 2 + (i % 16) / 8];
    }
    let pictures = [s.surf(1).ok_or("no picture")?];
    // A square: corners with their own depths (`z` at left top, right top, right bottom,
    // left bottom), the picture across it, one place in the light picture and one for shine.
    let square = |x0: f32, y0: f32, x1: f32, y1: f32, z: [f32; 4], l: [f32; 2], sh: [f32; 2]| -> Vec<f32> {
        let c = |x: f32, y: f32, z: f32, u: f32, v: f32| [x, y, z, u, v, 1.0, l[0], l[1], 1.0, sh[0], sh[1], 1.0];
        [c(x0, y0, z[0], 0.0, 0.0), c(x1, y0, z[1], 1.0, 0.0), c(x1, y1, z[2], 1.0, 1.0), c(x0, y1, z[3], 0.0, 1.0)].concat()
    };
    let job = |s: &mut Stage3d, corners: &[f32], parts: &[Part], marks: bool| -> Result<(), String> {
        let numbers = [0u32, 1, 2, 0, 2, 3];
        for (o, f) in s.corners(corners.len()).ok_or("no memory")?.iter_mut().zip(corners) {
            *o = f.to_bits();
        }
        s.indices(6).ok_or("no memory")?.copy_from_slice(&numbers);
        if s.draw(&pictures, parts, corners.len(), 6, marks) { Ok(()) } else { Err(String::from("a scene's job didn't finish")) }
    };
    let solid = |picture: u32, base: u32| Part { picture, filter: Filter::Linear, mix: Mix::Copy, depth: Use::Solid, cutout: false, mark: 0, highlight: false, first: 0, count: 6, base };
    let plain = |base: u32| Part { filter: Filter::Nearest, ..solid(WHITE, base) };
    let at = |s: &mut Stage3d, x: u32, y: u32| s.colour()[(y * w + x) as usize];
    let near = |got: u32, want: u32, by: u32, what: &str| if apart(got, want) <= by { Ok(()) } else { Err(format!("{} was {:#010x} (worked out: about {:#010x})", what, got, want)) };
    let depth_at = |s: &Stage3d, rows: &mut [u32], x: u32, y: u32| {
        s.depth_out(rows);
        f32::from_bits(rows[(y * w + x) as usize])
    };
    s.colour().fill(0xFF00_0000);
    s.depth_far();
    s.marks_none();
    // 1. Two plain squares in one job: a far one that slopes (each pixel its own depth, to
    // tell where each is kept), and a nearer one over part of it, its corners after the far
    // one's in the buffer.
    let far_z = |x: f32, y: f32| 0.6 + 0.3 * x / 64.0 + 0.1 * y / 48.0;
    let near_square = square(8.0, 8.0, 40.0, 40.0, [0.5; 4], lit(0.5, 0), lit(0.25, 1));
    let far_square = square(0.0, 0.0, 64.0, 48.0, [far_z(0.0, 0.0), far_z(64.0, 0.0), far_z(64.0, 48.0), far_z(0.0, 48.0)], lit(1.0, 3), lit(0.0, 1));
    let both = [far_square.clone(), near_square.clone()].concat();
    let t0 = crate::cpu::now_us();
    job(&mut s, &both, &[plain(4), plain(0)], false)?;
    let us = crate::cpu::now_us() - t0;
    near(at(&mut s, 50, 10), 0x8033_66CC, 6, "a plain square times a colour")?;
    near(at(&mut s, 12, 12), 0xBF80_4020, 6, "a second square in the same job, nearer and at half light,")?;
    // 2. A picture times the coloured light (no hole test yet: the hole comes out black).
    job(&mut s, &near_square, &[solid(0, 0)], false)?;
    near(at(&mut s, 12, 12), 0xBF60_2008, 6, "a picture times a coloured light")?;
    near(at(&mut s, 36, 12), 0xBF20_3010, 6, "the picture's second quarter")?;
    // 3. Its highlight: a second pass where the same surface is, white at a quarter, added;
    // the top byte kept.
    job(&mut s, &near_square, &[Part { mix: Mix::Add, depth: Use::Same, highlight: true, ..plain(0) }], false)?;
    near(at(&mut s, 12, 12), 0xBFA0_6048, 8, "a highlight added in a second pass")?;
    near(at(&mut s, 50, 10), 0x8033_66CC, 6, "what's beside the highlight")?;
    // 4. The depths, read back: the layout the chip keeps them in, as its registers said or
    // the other way.
    let places = [(12u32, 12u32, 0.5f32), (50, 10, far_z(50.5, 10.5)), (3, 44, far_z(3.5, 44.5)), (61, 2, far_z(61.5, 2.5)), (45, 30, far_z(45.5, 30.5)), (33, 5, far_z(33.5, 5.5))];
    let mut rows = alloc::vec![0u32; (w * h) as usize];
    let mut found = None;
    for swz in [crate::intelvd::swizzled(), !crate::intelvd::swizzled()] {
        DEPTH_SWIZZLED.store(swz, Relaxed);
        s.depth_out(&mut rows);
        let off = places.iter().map(|&(x, y, z)| real::fabsf(f32::from_bits(rows[(y * w + x) as usize]) - z)).fold(0.0f32, f32::max);
        if off < 0.003 {
            found = Some(swz);
            break;
        }
    }
    let Some(swz) = found else {
        return Err(format!("the depths read back aren't where they were drawn (at 12,12: {}; at 50,10: {}, worked out {})", f32::from_bits(rows[12 * 64 + 12]), f32::from_bits(rows[10 * 64 + 50]), far_z(50.5, 10.5)));
    };
    // And put back as rows, they must still hide what's behind them: a square between the
    // two is seen only beside the near one.
    s.depth_in(&rows);
    job(&mut s, &square(0.0, 0.0, 64.0, 48.0, [0.55; 4], lit(1.0, 0), lit(0.0, 1)), &[plain(0)], false)?;
    near(at(&mut s, 12, 12), 0xBFA0_6048, 8, "the near square, after its depths were put back,")?;
    near(at(&mut s, 50, 10), 0xBFFF_8040, 6, "a square in front of the far one")?;
    // 5. Glass over part of it (blue at half): laid over, the top byte kept, no depth
    // remembered.
    job(&mut s, &square(8.0, 8.0, 40.0, 40.0, [0.3; 4], lit(1.0, 3), lit(0.0, 1)), &[Part { mix: Mix::Over, depth: Use::Seen, ..plain(0) }], false)?;
    near(at(&mut s, 20, 20), 0xBF6A_638A, 8, "glass over a lit picture")?;
    let d = depth_at(&s, &mut rows, 20, 20);
    if real::fabsf(d - 0.5) > 0.003 {
        return Err(format!("glass was remembered in the depths ({} where 0.5 was)", d));
    }
    let mut said = format!("two draws in a job, a picture times a coloured light, highlights, glass; depths read back and put back{}; a 64x48 job of two draws in {} us", if swz { " (tiled memory swizzled)" } else { "" }, us);
    // 6. A picture's hole left out: the picture drawn again, this time nothing where it's
    // clear. (From here on a job that doesn't finish only loses what it tried.)
    let hole = job(&mut s, &near_square, &[Part { cutout: true, depth: Use::Seen, ..solid(0, 0) }], false);
    let holes = match &hole {
        Ok(()) => {
            // (At 30,30, where the hole is, what was there stays: the glass over the black the
            // hole was drawn as in step 2 and the highlight on it. Beside it the picture again.)
            let (through, beside) = (at(&mut s, 30, 30), at(&mut s, 12, 12));
            let ok = apart(through, 0x003A_5386) <= 8 && apart(beside, 0xBF60_2008) <= 8;
            if !ok {
                said.push_str(&format!("; a hole in a picture wasn't left out ({:#010x} through it, worked out about 0x003a5386; {:#010x} beside it, about 0xbf602008)", through, beside));
            }
            ok
        }
        Err(e) => {
            said.push_str(&format!("; with a hole in a picture, {}", e));
            false
        }
    };
    if !RCS.working() {
        return Ok(Scenes { said, holes: false, marks: false });
    }
    // 7. A shadow in two overlapping pieces (black at half): each pixel darkened once, its
    // top byte 0. (What's there, from step 6 or without it, is read first.)
    let before = [at(&mut s, 30, 30), at(&mut s, 50, 40), at(&mut s, 12, 12), at(&mut s, 60, 4)];
    let half = |c: u32| ((c >> 16 & 255) / 2) << 16 | ((c >> 8 & 255) / 2) << 8 | (c & 255) / 2;
    let mut marks = true;
    for piece in [(8.0, 8.0, 40.0, 40.0), (24.0, 24.0, 56.0, 44.0)] {
        if let Err(e) = job(&mut s, &square(piece.0, piece.1, piece.2, piece.3, [0.2; 4], lit(1.0, 2), lit(0.0, 1)), &[Part { mix: Mix::Shade, depth: Use::Nearer, mark: 1, ..plain(0) }], true) {
            said.push_str(&format!("; with a shadow's marks, {}", e));
            marks = false;
            break;
        }
    }
    if marks {
        let after = [at(&mut s, 30, 30), at(&mut s, 50, 40), at(&mut s, 12, 12), at(&mut s, 60, 4)];
        marks = (0..3).all(|k| apart(after[k], half(before[k])) <= 8) && apart(after[3], before[3]) <= 2;
        if !marks {
            said.push_str(&format!("; a shadow in two pieces didn't darken each pixel once (where both fall {:#010x} became {:#010x}, where one does {:#010x} became {:#010x}, beside them {:#010x} became {:#010x})", before[0], after[0], before[1], after[1], before[3], after[3]));
        }
    }
    Ok(Scenes { said, holes, marks })
}

/// The renderer started and tried on rectangles and triangles: what passes is granted.
fn basics() {
    match Render::new() {
        Some(r) => *RENDER.lock() = Some(r),
        None => {
            kprintln!("intelrender: no memory for the render engine's buffers");
            return;
        }
    }
    match test_2d() {
        Ok(msg) => {
            intelgt::grant(Can::Rects);
            kprintln!("intelrender: rectangles work ({})", msg);
        }
        Err(e) => {
            kprintln!("intelrender: the render engine isn't used: {}", e);
            return;
        }
    }
    if !RCS.working() {
        return;
    }
    match test_3d() {
        Ok(msg) => {
            intelgt::grant(Can::Triangles);
            kprintln!("intelrender: triangles work ({})", msg);
        }
        Err(e) => kprintln!("intelrender: triangles aren't used: {}", e),
    }
}

/// Start the renderer and try it (after the render engine's ring is running): rectangles,
/// triangles, then whole scenes. If a scene's job stops the engine, it's started again for
/// what worked before that job.
pub fn init() {
    basics();
    if !intelgt::can(Can::Triangles) {
        return;
    }
    let found = test_scene();
    if !RCS.working() {
        *RENDER.lock() = None;
        if intelgt::render_again() {
            kprintln!("intelrender: a scene's job stopped the render engine: started again, for what worked before");
            basics();
        }
    }
    match found {
        Ok(t) => {
            if RCS.working() && RENDER.lock().is_some() {
                intelgt::grant(Can::Scenes);
                if t.holes {
                    intelgt::grant(Can::Holes);
                }
                if t.marks {
                    intelgt::grant(Can::Marks);
                }
            }
            kprintln!(
                "intelrender: scenes work ({}){}{}",
                t.said,
                if t.holes { "; holes in pictures too" } else { "; things whose pictures have holes are the processor's" },
                if t.marks { "; shadows on a table too" } else { "; shadows on a table are the processor's" }
            );
        }
        Err(e) => kprintln!("intelrender: scenes aren't drawn by the chip: {}", e),
    }
}
