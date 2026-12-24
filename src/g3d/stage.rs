//! A stage: a camera over a table, a lamp, and solid things put on it, drawn by the 3D core
//! the way a graphics chip would (triangles through a vertex and a fragment stage, a depth
//! buffer), on every core. The games drawn in 3D and the Experiments are made on it.
//!
//! - **Things** are meshes: `block` (a box with its top edges cut), `plate`, `drum`,
//!   `prism` (any outline pulled upwards), `card`, and the core's sphere. Many small ones
//!   that look alike are gathered into one mesh first (`Batch`), each moved to its place:
//!   a draw call is spread over the cores each time, so a board of 480 tiles is one call,
//!   not 480. Pictures for their faces (a card's face, a tile's number) are drawn into one
//!   sheet (an atlas), and each face shows its part of it.
//! - **Light**: one lamp far away and some light from all round, a highlight, and for metal
//!   a reflection of a simple room (bright above, dark below, the lamp's glint). Anything
//!   else (water, a coat's pattern) brings its own shader (`draw`).
//! - **Shadows**: on the table, the things themselves flattened onto it along the light's
//!   direction (each place darkened once however many overlap); and from the lamp on
//!   everything solid, with soft edges: a shadow map (the solid things seen from the lamp)
//!   looked up for each sample after the picture is drawn, taking away the share of its light
//!   that's the lamp's (each solid thing's shader leaves that share in the pixel's top byte;
//!   table shadows set it to none, so nothing is darkened twice). Not when things were put
//!   under different lamps (each planet has its own sun).
//! - **Contact shading**: darker where things meet and in corners (ambient occlusion from
//!   the depth, at half size, smoothed).
//! - **Smooth edges**: four samples a pixel (multisampling) all the time; and while nothing
//!   moves, the same picture drawn again a fraction of a pixel aside each time and the
//!   pictures averaged (`post::Gather`), so a board at rest is smoother still.
//! - **Quality** (`quality`, `auto_quality`): each of those can be left out, and while
//!   pictures take long they're left out a step at a time (contact shading first, samples
//!   last), and come back when there's time. A scene that says it may be (`halving`) is
//!   then drawn at half the size and enlarged, if even the plainest pictures take long.
//! - **Where the pointer is**: a pixel's line of sight into the scene (`ray`), where it
//!   meets the table (`on_table`), and where a place on the table is on the screen (`spot`).
//!
//! The table is the xy plane, z up; lengths are whatever the scene likes. Free of the
//! kernel: the picture is handed over as pixels (`show_into`), and the time is the clock
//! the kernel gives (`set_clock`).

// (The whole stage is here; each game uses part.)
#![allow(dead_code)]

use alloc::vec;
use alloc::vec::Vec;

/// A pointer several cores write through, each to its own part.
struct Shared<T>(*mut T);
unsafe impl<T> Sync for Shared<T> {}

use super::math::{self, Mat4, V3};
use super::mesh::{Mesh, Vertex};
use super::post::Gather;
use super::{Address, Blend, Compare, Cull, Filter, Pipeline, Sampler, Shader, Target, Texture, Varyings, Viewport, V4};

/// The clock (microseconds), for how long a picture took: the kernel's, once it's given.
static CLOCK: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub fn set_clock(now_us: fn() -> u64) {
    CLOCK.store(now_us as usize, core::sync::atomic::Ordering::Relaxed);
}

pub(super) fn now_us() -> u64 {
    match CLOCK.load(core::sync::atomic::Ordering::Relaxed) {
        0 => 0,
        // SAFETY: only ever set from a `fn() -> u64` above.
        f => unsafe { core::mem::transmute::<usize, fn() -> u64>(f)() },
    }
}

/// How a thing looks.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    /// Its colour (multiplies the picture's, if it has one), and how solid (1: quite).
    pub colour: u32,
    pub alpha: f32,
    pub picture: Option<&'a Texture>,
    /// The share of light from all round, the highlight's strength, how much it shines by
    /// itself (a lamp), and how much it mirrors the room (chrome).
    pub ambient: f32,
    pub shine: f32,
    pub glow: f32,
    pub chrome: f32,
    /// Both sides drawn (thin things seen from behind).
    pub both: bool,
    /// The picture repeats (its coordinates beyond 0 to 1 wrap round), for ground that goes
    /// on.
    pub tile: bool,
}

impl Look<'_> {
    /// Matt plastic of this colour.
    pub const fn plain(colour: u32) -> Look<'static> {
        Look { colour, alpha: 1.0, picture: None, ambient: 0.42, shine: 0.25, glow: 0.0, chrome: 0.0, both: false, tile: false }
    }

    /// Showing a picture.
    pub fn with<'a>(picture: &'a Texture) -> Look<'a> {
        Look { colour: 0xFFFFFF, alpha: 1.0, picture: Some(picture), ambient: 0.48, shine: 0.12, glow: 0.0, chrome: 0.0, both: false, tile: false }
    }

    pub const fn shiny(mut self, shine: f32) -> Self {
        self.shine = shine;
        self
    }

    pub const fn chrome(mut self, chrome: f32) -> Self {
        self.chrome = chrome;
        self
    }

    pub const fn glowing(mut self, glow: f32) -> Self {
        self.glow = glow;
        self
    }

    pub const fn clear(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    pub const fn tiled(mut self) -> Self {
        self.tile = true;
        self
    }

    pub const fn two_sided(mut self) -> Self {
        self.both = true;
        self
    }
}

/// A picture's colour at (u, v), each from 0 to 1: the four pixels round the place mixed
/// (bilinear), in whole numbers, from the picture at full size. (The 3D core's own sampler
/// does more: smaller copies, slanted surfaces; the games' pictures are seen nearly face
/// on and about their own size, and this is three times as quick.)
#[inline(always)]
fn sample(t: &Texture, u: f32, v: f32) -> V4 {
    let (w, h) = (t.w as i32, t.h as i32);
    // (In 1/256 pixels; pixel centres are at the half.)
    let x = ((u * t.w as f32 - 0.5) * 256.0) as i32;
    let y = ((v * t.h as f32 - 0.5) * 256.0) as i32;
    let (x0, y0) = (x >> 8, y >> 8);
    let (fx, fy) = ((x & 255) as u32, (y & 255) as u32);
    let (xa, xb) = (x0.clamp(0, w - 1) as usize, (x0 + 1).clamp(0, w - 1) as usize);
    let (ya, yb) = (y0.clamp(0, h - 1) as usize * t.w, (y0 + 1).clamp(0, h - 1) as usize * t.w);
    let (p00, p10, p01, p11) = (t.px[ya + xa], t.px[ya + xb], t.px[yb + xa], t.px[yb + xb]);
    let mix = |shift: u32| -> f32 {
        let c = |p: u32| (p >> shift) & 255;
        let top = c(p00) * (256 - fx) + c(p10) * fx;
        let low = c(p01) * (256 - fx) + c(p11) * fx;
        (top * (256 - fy) + low * fy) as f32 * (1.0 / (255.0 * 65536.0))
    };
    [mix(16), mix(8), mix(0), mix(24)]
}

/// A picture's colour at a place given in 1/256 of its pixels (pixel centres at the half
/// taken off already: `(u * width - 0.5) * 256`), packed (A8R8G8B8): the four pixels round
/// the place mixed, their four parts at once, each in 16 bits of a 64-bit number (blue, red,
/// green, alpha). For runs of pixels.
#[inline(always)]
fn mixed_px(t: &Texture, x: i32, y: i32) -> u32 {
    const PARTS: u64 = 0x00FF_00FF_00FF_00FF;
    const HALF: u64 = 0x0080_0080_0080_0080;
    let (w, h) = (t.w as i32, t.h as i32);
    if w <= 0 || h <= 0 || t.px.len() < t.w * t.h {
        return 0;
    }
    let (x0, y0) = (x >> 8, y >> 8);
    let (fx, fy) = ((x & 255) as u64, (y & 255) as u64);
    // (Inside the picture, the usual case: no edge to keep to.)
    let (xa, xb, ya, yb) = if (x0 as u32) < (w - 1) as u32 && (y0 as u32) < (h - 1) as u32 {
        (x0 as usize, x0 as usize + 1, y0 as usize * t.w, (y0 as usize + 1) * t.w)
    } else {
        (x0.clamp(0, w - 1) as usize, (x0 + 1).clamp(0, w - 1) as usize, y0.clamp(0, h - 1) as usize * t.w, (y0 + 1).clamp(0, h - 1) as usize * t.w)
    };
    let apart = |p: u32| -> u64 { (p as u64 & 0x00FF_00FF) | ((p as u64 >> 8) & 0x00FF_00FF) << 32 };
    // SAFETY: each index is a row inside the picture plus a column inside it, and the
    // picture holds width times height pixels (checked above).
    let (p00, p10, p01, p11) = unsafe { (*t.px.get_unchecked(ya + xa), *t.px.get_unchecked(ya + xb), *t.px.get_unchecked(yb + xa), *t.px.get_unchecked(yb + xb)) };
    let top = ((apart(p00) * (256 - fx) + apart(p10) * fx + HALF) >> 8) & PARTS;
    let low = ((apart(p01) * (256 - fx) + apart(p11) * fx + HALF) >> 8) & PARTS;
    let c = ((top * (256 - fy) + low * fy + HALF) >> 8) & PARTS;
    c as u32 | ((c >> 32) as u32) << 8
}

/// As `sample`, but the colour stays packed.
#[inline(always)]
fn sample_px(t: &Texture, u: f32, v: f32) -> u32 {
    mixed_px(t, ((u * t.w as f32 - 0.5) * 256.0) as i32, ((v * t.h as f32 - 0.5) * 256.0) as i32)
}

/// Two packed colours mixed, `f` of the second (0 to 256).
#[inline(always)]
fn mix_px(a: u32, b: u32, f: u64) -> u32 {
    const PARTS: u64 = 0x00FF_00FF_00FF_00FF;
    let apart = |p: u32| -> u64 { (p as u64 & 0x00FF_00FF) | ((p as u64 >> 8) & 0x00FF_00FF) << 32 };
    let c = ((apart(a) * (256 - f) + apart(b) * f + 0x0080_0080_0080_0080) >> 8) & PARTS;
    c as u32 | ((c >> 32) as u32) << 8
}

/// `sample_px`, the picture repeating if its sampler says so.
#[inline(always)]
fn sample_px_in(t: &Texture, s: Sampler, u: f32, v: f32) -> u32 {
    if matches!(s.address, Address::Repeat) {
        sample_px(t, u - floor(u), v - floor(v))
    } else {
        sample_px(t, u, v)
    }
}

/// `sample_mip`, packed.
#[inline(always)]
fn sample_mip_px(t: &Texture, s: Sampler, u: f32, v: f32, ddx: [f32; 2], ddy: [f32; 2]) -> u32 {
    let (w, h) = (t.w as f32, t.h as f32);
    let (ax, ay, bx, by) = (ddx[0] * w, ddx[1] * h, ddy[0] * w, ddy[1] * h);
    let r2 = (ax * ax + ay * ay).max(bx * bx + by * by);
    if !(r2 > 1.0) || t.mips.is_empty() {
        return sample_px_in(t, s, u, v);
    }
    let bits = r2.to_bits();
    let lod = 0.5 * (((bits >> 23) & 255) as f32 - 127.0 + (bits & 0x7F_FFFF) as f32 * (1.0 / 8_388_608.0));
    // (Half a level sharper: ground seen at a slant is squeezed one way only, and the copy
    // that suits that way blurs the other.)
    let lod = (lod - 0.5).clamp(0.0, t.mips.len() as f32);
    let l0 = lod as usize;
    let f = lod - l0 as f32;
    let a = sample_px_in(t.level(l0), s, u, v);
    if f < 0.03 || l0 >= t.mips.len() {
        return a;
    }
    mix_px(a, sample_px_in(t.level(l0 + 1), s, u, v), (f * 256.0) as u64)
}

/// The same, the picture repeating if its sampler says so.
#[inline(always)]
fn sample_in(t: &Texture, s: Sampler, u: f32, v: f32) -> V4 {
    if matches!(s.address, Address::Repeat) {
        sample(t, u - real::floorf(u), v - real::floorf(v))
    } else {
        sample(t, u, v)
    }
}

/// The same where the picture is shrunk on the screen (ground running into the distance):
/// from its two smaller copies nearest the screen's pixels in size, mixed (trilinear), so it
/// doesn't shimmer as things move. `ddx`, `ddy`: how fast (u, v) change a pixel across and
/// down. A picture without smaller copies, or shown at its own size or bigger, is sampled as
/// it is.
#[inline(always)]
fn sample_mip(t: &Texture, s: Sampler, u: f32, v: f32, ddx: [f32; 2], ddy: [f32; 2]) -> V4 {
    let (w, h) = (t.w as f32, t.h as f32);
    // How many of the picture's pixels a screen pixel spans, squared (the larger way).
    let (ax, ay, bx, by) = (ddx[0] * w, ddx[1] * h, ddy[0] * w, ddy[1] * h);
    let r2 = (ax * ax + ay * ay).max(bx * bx + by * by);
    if !(r2 > 1.0) || t.mips.is_empty() {
        return sample_in(t, s, u, v);
    }
    // Half its logarithm to base 2 is the level: the number's exponent, and its mantissa
    // taken as a straight line (within 0.05 of a level).
    let bits = r2.to_bits();
    let lod = 0.5 * (((bits >> 23) & 255) as f32 - 127.0 + (bits & 0x7F_FFFF) as f32 * (1.0 / 8_388_608.0));
    // (Half a level sharper: ground seen at a slant is squeezed one way only, and the copy
    // that suits that way blurs the other.)
    let lod = (lod - 0.5).clamp(0.0, t.mips.len() as f32);
    let l0 = lod as usize;
    let f = lod - l0 as f32;
    let a = sample_in(t.level(l0), s, u, v);
    if f < 0.03 || l0 >= t.mips.len() {
        return a;
    }
    let b = sample_in(t.level(l0 + 1), s, u, v);
    core::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
}

/// The whole number at or below `v` (quicker than `real::floorf` here, where numbers are small).
#[inline(always)]
fn floor(v: f32) -> f32 {
    let t = v as i32 as f32;
    if t > v { t - 1.0 } else { t }
}

fn rgb_v(c: u32) -> V3 {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

/// The games' fragment stage. Varyings: 0 the normal, 1 the place (both in the world), 2
/// the picture's coordinates. A solid thing's alpha is how much of its light comes from the
/// lamp (the stage takes that away where the lamp is hidden: `Stage::end`).
struct Surface<'a> {
    mvp: Mat4,
    model: Mat4,
    light: V3,
    eye: V3,
    colour: V3,
    alpha: f32,
    picture: Option<(&'a Texture, Sampler)>,
    ambient: f32,
    shine: f32,
    glow: f32,
    chrome: f32,
}

impl Shader for Surface<'_> {
    type Vertex = Vertex;
    const VARYINGS: usize = 3;

    fn vertex(&self, v: &Vertex, out: &mut Varyings) -> V4 {
        let n = self.model.direction(v.normal);
        let p = self.model.point(v.pos);
        out[0] = [n[0], n[1], n[2], 0.0];
        out[1] = [p[0], p[1], p[2], 1.0];
        out[2] = [v.uv[0], v.uv[1], 0.0, 0.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        let mut c = self.colour;
        let mut alpha = self.alpha;
        if let Some((t, s)) = self.picture {
            let x = sample_in(t, s, var[2][0], var[2][1]);
            c = [c[0] * x[0], c[1] * x[1], c[2] * x[2]];
            alpha *= x[3];
        }
        if alpha < 0.004 {
            return None;
        }
        let mut n = math::normalize([var[0][0], var[0][1], var[0][2]]);
        if !front {
            n = math::scale(n, -1.0);
        }
        let diffuse = math::dot(n, self.light).max(0.0);
        let lit = self.ambient + (1.0 - self.ambient) * diffuse;
        let mut out = [c[0] * lit, c[1] * lit, c[2] * lit];
        // How much is the lamp's: its share of the light, then the highlight and glint.
        let mut from_lamp = (lit - self.ambient) * (1.0 - self.chrome);
        let mut total = lit;
        if self.shine > 0.0 || self.chrome > 0.0 {
            let view = math::normalize(math::sub(self.eye, [var[1][0], var[1][1], var[1][2]]));
            if self.chrome > 0.0 {
                // What a mirror here would show of a plain room: light above, dark below, a
                // bright band where they meet, and the lamp.
                let r = math::sub(math::scale(n, 2.0 * math::dot(n, view)), view);
                let up = r[2];
                let band = (1.0 - (up * 3.0) * (up * 3.0)).max(0.0);
                let room = if up > 0.0 { 0.42 + 0.5 * up } else { 0.16 + 0.12 * up };
                let mut glint = math::dot(r, self.light).max(0.0);
                for _ in 0..4 {
                    glint *= glint;
                }
                let m = room + 0.35 * band + 1.2 * glint;
                for k in 0..3 {
                    out[k] += (c[k] * m - out[k]) * self.chrome;
                }
                from_lamp += 1.2 * glint * self.chrome;
                total += (m - lit) * self.chrome;
            }
            if self.shine > 0.0 && diffuse > 0.0 {
                let h = math::normalize(math::add(view, self.light));
                let mut s = math::dot(n, h).max(0.0);
                for _ in 0..5 {
                    s *= s;
                }
                let s = s * self.shine;
                out = [out[0] + s, out[1] + s, out[2] + s];
                from_lamp += s;
                total += s;
            }
        }
        if self.glow > 0.0 {
            for k in 0..3 {
                out[k] += (c[k] - out[k]) * self.glow;
            }
            from_lamp *= 1.0 - self.glow;
        }
        let a = if self.alpha >= 1.0 { (from_lamp / total.max(1e-3)).clamp(0.0, 1.0) } else { alpha };
        Some([out[0], out[1], out[2], a])
    }
}

/// The quick stage for most things: the light is worked out at the corners (for a flat face
/// that's the same as at every pixel, and for a round thing far off near enough) and each
/// pixel only takes it, with the picture's colour. One varying: the picture's coordinates,
/// the light, and the highlight. A solid thing's alpha is the lamp's share of its light.
/// `MIP`: its picture has smaller copies, chosen by how fast it changes across the screen.
struct Matt<'a, const MIP: bool> {
    mvp: Mat4,
    model: Mat4,
    light: V3,
    eye: V3,
    colour: V3,
    alpha: f32,
    picture: Option<(&'a Texture, Sampler)>,
    ambient: f32,
    shine: f32,
    glow: f32,
    /// Leave the lamp's share in the alpha (for shadows from it); else 1.
    share: bool,
    /// 1, or -1 for the light on a thin thing's back (the graphics chip's path).
    flip: f32,
}

impl<const MIP: bool> Matt<'_, MIP> {
    /// The lamp's share of light `lit` (glow included) with highlight `shine` added.
    #[inline]
    fn from_lamp(&self, lit: f32, shine: f32) -> f32 {
        let base = self.ambient + (1.0 - self.ambient) * self.glow;
        (((lit - base) * (1.0 - self.glow) + shine) / (lit + shine).max(1e-3)).clamp(0.0, 1.0)
    }
}

impl<const MIP: bool> Shader for Matt<'_, MIP> {
    type Vertex = Vertex;
    const VARYINGS: usize = 1;
    const DERIVATIVES: bool = MIP;

    fn vertex(&self, v: &Vertex, out: &mut Varyings) -> V4 {
        let n = math::scale(math::normalize(self.model.direction(v.normal)), self.flip);
        let diffuse = math::dot(n, self.light).max(0.0);
        let lit = self.ambient + (1.0 - self.ambient) * diffuse;
        let mut shine = 0.0;
        if self.shine > 0.0 && diffuse > 0.0 {
            let view = math::normalize(math::sub(self.eye, self.model.point(v.pos)));
            let mut s = math::dot(n, math::normalize(math::add(view, self.light))).max(0.0);
            for _ in 0..5 {
                s *= s;
            }
            shine = s * self.shine;
        }
        out[0] = [v.uv[0], v.uv[1], lit + (1.0 - lit) * self.glow, shine];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    #[inline(always)]
    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        self.fragment_d(var, &[[0.0; 4]; super::MAX_VARYINGS], &[[0.0; 4]; super::MAX_VARYINGS], front)
    }

    #[inline(always)]
    fn fragment_d(&self, var: &Varyings, dx: &Varyings, dy: &Varyings, _front: bool) -> Option<V4> {
        let (lit, shine) = (var[0][2], var[0][3]);
        let solid = self.alpha >= 1.0;
        match self.picture {
            Some((t, s)) => {
                let x = if MIP { sample_mip(t, s, var[0][0], var[0][1], [dx[0][0], dx[0][1]], [dy[0][0], dy[0][1]]) } else { sample_in(t, s, var[0][0], var[0][1]) };
                let alpha = self.alpha * x[3];
                if alpha < 0.004 {
                    return None;
                }
                let a = if !solid { alpha } else if self.share { self.from_lamp(lit, shine) } else { 1.0 };
                Some([self.colour[0] * x[0] * lit + shine, self.colour[1] * x[1] * lit + shine, self.colour[2] * x[2] * lit + shine, a])
            }
            None => {
                let a = if !solid { self.alpha } else if self.share { self.from_lamp(lit, shine) } else { 1.0 };
                Some([self.colour[0] * lit + shine, self.colour[1] * lit + shine, self.colour[2] * lit + shine, a])
            }
        }
    }

    const RUNS: bool = true;

    /// A run of a solid thing's pixels: the light and highlight four pixels at a time, the
    /// picture's colour mixed and lit in whole numbers.
    fn run(&self, r: &super::Run, wanted: u64, out: &mut [u32], write_alpha: bool) -> u64 {
        use crate::math::f4;
        if self.alpha < 1.0 {
            return super::run_by_fragment(self, r, wanted, out, write_alpha);
        }
        let n = out.len() & !3;
        let mut drawn = wanted;
        let (zero, one, half, c255) = (f4::splat(0.0), f4::splat(1.0), f4::splat(0.5), f4::splat(255.0));
        // (A number from 0 to 1, as a part of a pixel.)
        let to8 = |v: f4::F4| f4::to_i4(f4::madd(half, f4::min(f4::max(v, zero), one), c255));
        let share = write_alpha && self.share;
        let base = self.ambient + (1.0 - self.ambient) * self.glow;
        let (v0, d0) = (&r.var[0], &r.dx[0]);
        let (iw0, iwd) = (f4::splat(r.iw), f4::splat(r.iw_dx));
        let (lit0, litd, shine0, shined) = (f4::splat(v0[2]), f4::splat(d0[2]), f4::splat(v0[3]), f4::splat(d0[3]));
        let (cr, cg, cb) = (f4::splat(self.colour[0]), f4::splat(self.colour[1]), f4::splat(self.colour[2]));
        let mut k0 = 0;
        while k0 < n {
            if (wanted >> k0) & 15 == 0 {
                k0 += 4;
                continue;
            }
            let kf = k0 as f32;
            let idx = f4::load(&[kf, kf + 1.0, kf + 2.0, kf + 3.0], 0);
            let w = f4::div(one, f4::madd(iw0, idx, iwd));
            let lit = f4::mul(f4::madd(lit0, idx, litd), w);
            let shine = f4::mul(f4::madd(shine0, idx, shined), w);
            // The top byte: the lamp's share of the light (as `from_lamp`), or all of it.
            let top = if share {
                let lamp = f4::madd(shine, f4::sub(lit, f4::splat(base)), f4::splat(1.0 - self.glow));
                to8(f4::div(lamp, f4::max(f4::add(lit, shine), f4::splat(1e-3))))
            } else {
                f4::splat_i4(255)
            };
            let px = match self.picture {
                None => f4::pack(top, to8(f4::madd(shine, lit, cr)), to8(f4::madd(shine, lit, cg)), to8(f4::madd(shine, lit, cb))),
                Some((t, s)) => {
                    let (uv, vv) = (f4::mul(f4::madd(f4::splat(v0[0]), idx, f4::splat(d0[0])), w), f4::mul(f4::madd(f4::splat(v0[1]), idx, f4::splat(d0[1])), w));
                    let (u, v) = (f4::store(uv), f4::store(vv));
                    let wv = f4::store(w);
                    // (Without smaller copies: where in the picture, in 1/256 pixels, four at
                    // once; a repeating picture's place taken from its whole part on.)
                    let place = |c: f4::F4, size: usize| {
                        let c = if matches!(s.address, Address::Repeat) { f4::sub(c, f4::floor(c)) } else { c };
                        f4::to_int(f4::sub(f4::mul(c, f4::splat(size as f32 * 256.0)), f4::splat(128.0)))
                    };
                    let (xi, yi) = if MIP { ([0; 4], [0; 4]) } else { (place(uv, t.w), place(vv, t.h)) };
                    // The picture's colour at each pixel (the mixing in whole numbers), then
                    // times the thing's colour and the light, plus the highlight, four at once.
                    let mut tex = [0u32; 4];
                    for i in 0..4 {
                        let k = k0 + i;
                        if wanted >> k & 1 == 0 {
                            continue;
                        }
                        let c = if MIP {
                            let (dy, wi) = (&r.dy[0], wv[i]);
                            sample_mip_px(t, s, u[i], v[i], [(d0[0] - u[i] * r.iw_dx) * wi, (d0[1] - v[i] * r.iw_dx) * wi], [(dy[0] - u[i] * r.iw_dy) * wi, (dy[1] - v[i] * r.iw_dy) * wi])
                        } else {
                            mixed_px(t, xi[i], yi[i])
                        };
                        // (Where the picture is clear, nothing is drawn.)
                        if c >> 24 <= 1 {
                            drawn &= !(1 << k);
                        }
                        tex[i] = c;
                    }
                    let tex = f4::load_i4(&tex);
                    let l = f4::mul(lit, f4::splat(1.0 / 255.0));
                    f4::pack(
                        top,
                        to8(f4::madd(shine, f4::mul(f4::part::<16>(tex), l), cr)),
                        to8(f4::madd(shine, f4::mul(f4::part::<8>(tex), l), cg)),
                        to8(f4::madd(shine, f4::mul(f4::part0(tex), l), cb)),
                    )
                }
            };
            // SAFETY: `out` holds whole fours.
            unsafe { f4::store_i4(out.as_mut_ptr().add(k0), px) };
            k0 += 4;
        }
        drawn
    }
}

/// Shadows on the table: each sample they fall on marked with one number (`Stage::shade`).
struct Mark {
    mvp: Mat4,
    colour: V4,
}

impl Shader for Mark {
    type Vertex = Vertex;
    const VARYINGS: usize = 0;

    fn vertex(&self, v: &Vertex, _out: &mut Varyings) -> V4 {
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    #[inline(always)]
    fn fragment(&self, _var: &Varyings, _front: bool) -> Option<V4> {
        Some(self.colour)
    }

    const RUNS: bool = true;

    fn run(&self, _r: &super::Run, wanted: u64, out: &mut [u32], write_alpha: bool) -> u64 {
        out.fill(super::blend(Blend::Opaque, self.colour, 0, write_alpha));
        wanted
    }
}

/// The lamp's view of solid things, for the shadow map: depth only.
struct Caster {
    vp: Mat4,
}

impl Shader for Caster {
    type Vertex = V3;
    const VARYINGS: usize = 0;

    fn vertex(&self, p: &V3, _out: &mut Varyings) -> V4 {
        self.vp.transform([p[0], p[1], p[2], 1.0])
    }

    fn fragment(&self, _var: &Varyings, _front: bool) -> Option<V4> {
        Some([0.0; 4])
    }

    // (Depth alone: runs of pixels need no colouring at all.)
    const RUNS: bool = true;

    fn run(&self, _r: &super::Run, wanted: u64, out: &mut [u32], _write_alpha: bool) -> u64 {
        out.fill(0);
        wanted
    }
}

/// The lamp's view of the solid things (how far its light gets, `n` by `n`), and what turns
/// a sample's place on the screen and its depth into a place in that view.
struct Lamp {
    map: Vec<f32>,
    n: usize,
    /// The nearest depth in each 8 by 8 of the map and the eight round it (`n / 8` a side):
    /// a place nearer the lamp than that is lit, without looking further.
    nearest: Vec<f32>,
    ns: usize,
    /// Each sample column's and row's slant of the line of sight.
    across: Vec<f32>,
    down: Vec<f32>,
    /// The camera's forward, right and up through the lamp's matrix (the first two parts in
    /// the map's pixels), and the camera's own place there.
    fwd: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    base: [f32; 3],
    near: f32,
    far: f32,
}

impl Lamp {
    /// How much of the lamp is hidden (0 to 1) from sample `si` of pixel (x, y), whose depth
    /// is `z`: three by three of the map's pixels round its place, weighed as four looks each
    /// between four of them (soft over about two pixels).
    #[inline(always)]
    fn hidden(&self, x: usize, y: usize, si: usize, z: f32) -> f32 {
        let (n, map) = (self.n, &self.map);
        let (nx, ny) = (self.across[x * self.ns + si], self.down[y * self.ns + si]);
        let d = self.far * self.near / (self.far - z * (self.far - self.near));
        let at = |k: usize| self.base[k] + d * (self.fwd[k] + self.right[k] * nx + self.up[k] * ny);
        let (tx, ty, rz) = (at(0), at(1), at(2));
        let (fx, fy) = (floor(tx), floor(ty));
        let (ax, ay) = (tx - fx, ty - fy);
        let (ix, iy) = (fx as i64 - 1, fy as i64 - 1);
        if ix < -2 || iy < -2 || ix >= n as i64 + 1 || iy >= n as i64 + 1 {
            return 0.0;
        }
        // (Nothing near its place in the map is nearer the lamp: lit.)
        let cells = n / 8;
        if rz <= self.nearest[(iy.max(0) as usize / 8).min(cells - 1) * cells + (ix.max(0) as usize / 8).min(cells - 1)] {
            return 0.0;
        }
        let wx = [1.0 - ax, 1.0, ax];
        let wy = [1.0 - ay, 1.0, ay];
        // (Wholly inside the map, the usual case: no checks.)
        if ix >= 0 && iy >= 0 && ix + 2 < n as i64 && iy + 2 < n as i64 {
            let mut sum = 0.0;
            for (b, &wb) in wy.iter().enumerate() {
                let row = &map[(iy as usize + b) * n + ix as usize..][..3];
                let mut r = 0.0;
                for a in 0..3 {
                    if row[a] < rz {
                        r += wx[a];
                    }
                }
                sum += r * wb;
            }
            return sum * 0.25;
        }
        let mut sum = 0.0;
        for (b, &wb) in wy.iter().enumerate() {
            let j = iy + b as i64 + 1;
            if j < 0 || j >= n as i64 {
                continue;
            }
            let row = &map[j as usize * n..j as usize * n + n];
            for (a, &wa) in wx.iter().enumerate() {
                let i = ix + a as i64 + 1;
                if i >= 0 && i < n as i64 && row[i as usize] < rz {
                    sum += wa * wb;
                }
            }
        }
        sum * 0.25
    }
}

/// `buf` filled with `v`, a part a core (the big buffers take a while on one).
fn fill<T: Copy + Sync>(buf: &mut [T], v: T) {
    const PART: usize = 1 << 16;
    let n = buf.len();
    if n < PART * 2 {
        buf.fill(v);
        return;
    }
    let p = Shared(buf.as_mut_ptr());
    crate::math::par::run(n.div_ceil(PART), &|i| {
        let p = &p;
        let (a, b) = (i * PART, ((i + 1) * PART).min(n));
        // SAFETY: each part fills its own stretch.
        unsafe { core::slice::from_raw_parts_mut(p.0.add(a), b - a) }.fill(v);
    });
}

const SMOOTH: u32 = 4;

/// How the stage's pictures are made.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quality {
    /// Samples a pixel: 1, or 4 (smooth edges while things move: multisampling).
    pub samples: usize,
    /// Shadows from the lamp on all solid things (a shadow map), as well as the ones the
    /// scene puts on the table.
    pub shadows: bool,
    /// Shading where things meet and in corners (ambient occlusion, from the depth).
    pub contact: bool,
}

impl Quality {
    pub const BEST: Quality = Quality { samples: 4, shadows: true, contact: true };
    pub const PLAIN: Quality = Quality { samples: 1, shadows: false, contact: false };
    /// The steps `auto_quality` takes down from the best while pictures take too long.
    const STEPS: [Quality; 4] = [Quality::BEST, Quality { samples: 4, shadows: true, contact: false }, Quality { samples: 4, shadows: false, contact: false }, Quality::PLAIN];

    fn and(self, o: Quality) -> Quality {
        Quality { samples: self.samples.min(o.samples), shadows: self.shadows && o.shadows, contact: self.contact && o.contact }
    }
}

/// How much of the lamp's light a shadow from it takes away (the rest stands for light
/// coming round from the room).
const SHADOW: f32 = 0.7;
/// How dark contact shading gets at most.
const CONTACT: f32 = 0.55;

pub struct Stage {
    pub w: usize,
    pub h: usize,
    /// How big a picture was asked for: `w` by `h`, or twice each while pictures are drawn
    /// at half the size and enlarged as they're shown (`halved`): the last thing left out
    /// where a scene (`may_halve`) is still slow drawn plain, as one whose water or sand is
    /// coloured by its own shader is in a big window. Everything asked of the stage by
    /// where it is in the picture (`ray`, `spot`) goes by the size asked for.
    full: (usize, usize),
    halved: bool,
    may_halve: bool,
    /// The finished picture.
    px: Vec<u32>,
    /// What things are drawn into: colours and depths, `now.samples` a pixel side by side.
    /// A solid thing's top byte holds how much of its light is the lamp's.
    work: Vec<u32>,
    depth: Vec<f32>,
    /// The part of the picture that doesn't change, kept to start each frame from.
    kept: Vec<u32>,
    kept_depth: Vec<f32>,
    kept_casters: (Vec<V3>, Vec<V3>, Option<V3>, bool),
    /// How pictures were made when it was kept (a change since means it's drawn again).
    kept_now: Quality,
    /// Where shadows fall on the table: each sample marked with the call's number.
    shade: Vec<u32>,
    stamp: u32,
    /// The key of the last picture finished.
    ended: Option<u64>,
    has_kept: bool,
    view_proj: Mat4,
    pub eye: V3,
    forward: V3,
    right: V3,
    up: V3,
    tan_half: f32,
    near: f32,
    far: f32,
    /// How far the camera is from what it looks at.
    focus: f32,
    /// Towards the lamp.
    pub light: V3,
    aside: (f32, f32),
    gather: Gather,
    /// The first picture of this key is only in `px` so far, not yet in the average.
    first_waits: bool,
    key: u64,
    still: bool,
    /// How long the last picture took to draw (microseconds), and how many triangles.
    pub took_us: u64,
    pub triangles: u32,
    started: u64,
    /// Of that: drawing the things, shadows from the lamp, making samples into pixels, and
    /// contact shading (microseconds).
    pub phases_us: [u64; 4],
    /// The most the pictures may have (`Quality::BEST` unless a scene says), and whether it's
    /// lowered a step at a time while pictures take long (and raised again when they're quick).
    pub quality: Quality,
    pub auto_quality: bool,
    /// What this picture has.
    now: Quality,
    level: usize,
    slow_avg: u64,
    cooldown: u32,
    /// Pictures to go before a step up is tried again (after one proved too slow).
    wait_up: u32,
    /// Pictures finished, and what there is to say about them for the log (`take_note`).
    pictures: u32,
    noted: u32,
    note: Option<alloc::string::String>,
    /// `px` was drawn on directly (`pixels_mut`) since the samples were made from it.
    px_newer: bool,
    resolve: super::Resolve,
    /// Solid things' triangles this picture, in the world (seen from one side; from both),
    /// and the lamp they were put under (`mixed`: more than one, so no shadow map).
    casters: Vec<V3>,
    casters_both: Vec<V3>,
    caster_light: Option<V3>,
    mixed: bool,
    map: Vec<f32>,
    contact_buf: (Vec<f32>, Vec<f32>, Vec<f32>),
    /// The graphics chip may draw this stage's pictures, where there is one Theos draws
    /// with (`chip`); and whether it draws this picture.
    pub use_chip: bool,
    on_chip: bool,
    chip: super::chip::Queue,
    /// Pictures to go before the chip is tried again (it was slower than the processor, or
    /// stopped), this picture's time in the chip's calls, and how often the picture was
    /// brought back from it.
    chip_rest: u32,
    chip_slow: u32,
    chip_us: u64,
    chip_back: u32,
    /// Parts given to the chip this picture, and pictures in a row it was given none.
    chip_parts: u32,
    chip_idle: u32,
    /// A part of this picture was lost (the chip stopped half-way): it's drawn again.
    spoilt: bool,
    kept_chip: bool,
}

impl Stage {
    pub fn new() -> Stage {
        Stage {
            full: (0, 0),
            halved: false,
            may_halve: false,
            w: 0,
            h: 0,
            px: Vec::new(),
            work: Vec::new(),
            depth: Vec::new(),
            kept: Vec::new(),
            kept_depth: Vec::new(),
            kept_casters: (Vec::new(), Vec::new(), None, false),
            kept_now: Quality::BEST,
            has_kept: false,
            shade: Vec::new(),
            stamp: 0,
            ended: None,
            view_proj: Mat4::IDENTITY,
            eye: [0.0, -10.0, 10.0],
            forward: [0.0, 0.7, -0.7],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.7, 0.7],
            tan_half: 0.4,
            near: 0.7,
            far: 170.0,
            focus: 14.0,
            light: math::normalize([-0.35, -0.45, 0.82]),
            aside: (0.0, 0.0),
            gather: Gather::new(1, 1),
            first_waits: false,
            key: 0,
            still: false,
            took_us: 0,
            triangles: 0,
            started: 0,
            phases_us: [0; 4],
            quality: Quality::BEST,
            auto_quality: true,
            now: Quality::BEST,
            level: 0,
            slow_avg: 0,
            cooldown: 0,
            wait_up: 0,
            pictures: 0,
            noted: 0,
            note: None,
            px_newer: false,
            resolve: super::Resolve::new(),
            casters: Vec::new(),
            casters_both: Vec::new(),
            caster_light: None,
            mixed: false,
            map: Vec::new(),
            contact_buf: (Vec::new(), Vec::new(), Vec::new()),
            use_chip: true,
            on_chip: false,
            chip: super::chip::Queue::new(),
            chip_rest: 0,
            chip_slow: 0,
            chip_us: 0,
            chip_back: 0,
            chip_parts: 0,
            chip_idle: 0,
            spoilt: false,
            kept_chip: false,
        }
    }

    /// This stage's pictures may be drawn at half the size and enlarged while even the
    /// plainest take long (`halved`): for scenes of water and sand, where a soft picture
    /// that moves is better than a sharp one that jerks; not for anything with words on it.
    pub fn halving(mut self) -> Stage {
        self.may_halve = true;
        self
    }

    /// Whether they are just now.
    pub fn is_halved(&self) -> bool {
        self.halved
    }

    /// What this picture gets: `quality`, lowered a step while the last pictures took over
    /// 45 ms on average, raised a step again once they take under 15 ms (and not for some
    /// 1,500 pictures after a step proved too slow, so nothing comes and goes).
    fn choose_quality(&mut self) {
        let before = self.level;
        if !self.auto_quality {
            self.level = 0;
            self.now = self.quality;
        } else {
            self.slow_avg = (self.slow_avg * 3 + self.took_us) / 4;
            self.wait_up = self.wait_up.saturating_sub(1);
            if self.cooldown > 0 {
                self.cooldown -= 1;
            } else if self.slow_avg > 45_000 && self.level + 1 < Quality::STEPS.len() {
                self.level += 1;
                self.cooldown = 6;
                self.wait_up = 1500;
            } else if self.slow_avg < 15_000 && self.level > 0 && self.wait_up == 0 && !self.halved {
                self.level -= 1;
                self.cooldown = 30;
            }
            self.now = self.quality.and(Quality::STEPS[self.level]);
        }
        // The graphics chip draws this picture, if there is one and the stage may use it:
        // one sample a pixel then. Where its pictures take long even plain (a scene whose
        // things mostly have to come back to the processor), it's left out for a while.
        let was = self.on_chip;
        self.chip_rest = self.chip_rest.saturating_sub(1);
        if was && self.auto_quality && self.slow_avg > 45_000 && self.level + 1 == Quality::STEPS.len() && self.cooldown == 0 {
            // (Longer each time it proves slow again, so trying it doesn't keep interrupting.)
            self.chip_rest = 3000 << self.chip_slow.min(5);
            self.chip_slow += 1;
            self.level = 0;
            self.cooldown = 6;
            self.now = self.quality.and(Quality::STEPS[0]);
        }
        self.on_chip = self.use_chip && self.chip_rest == 0 && super::chip::able() & super::chip::can::SCENES != 0;
        if self.on_chip {
            self.now.samples = 1;
        }
        if self.now.samples != 4 {
            self.now.samples = 1;
        }
        // Plain, by the processor, and still slow: at half the size, a quarter of the dots
        // (and at its own size again once that would be quick enough).
        let was_halved = self.halved;
        if !self.may_halve || !self.auto_quality || self.on_chip || self.level + 1 < Quality::STEPS.len() {
            self.halved = false;
        } else if !self.halved && self.slow_avg > 45_000 && self.cooldown == 0 {
            self.halved = true;
            (self.cooldown, self.wait_up) = (6, 1500);
        } else if self.halved && self.slow_avg < 8_000 && self.wait_up == 0 {
            self.halved = false;
            self.cooldown = 30;
        }
        if self.halved != was_halved && self.level == before && was == self.on_chip && self.noted < 12 {
            self.noted += 1;
            self.note = Some(self.describe(if self.halved { "pictures took long: now at half the size, enlarged," } else { "pictures are quick: now at their own size," }));
        }
        // (Said when it changes; the first pictures' line says who draws them anyway.)
        if was != self.on_chip && self.pictures > 0 && self.noted < 12 {
            self.noted += 1;
            self.note = Some(self.describe(if self.on_chip { "now" } else if self.chip_rest > 0 { "the graphics chip's pictures took long: now" } else { "the graphics chip stopped: now" }));
        }
        if self.level != before && was == self.on_chip && self.noted < 12 {
            self.noted += 1;
            self.note = Some(self.describe(if self.level > before { "pictures took long: now" } else { "pictures are quick: now" }));
        }
        if self.has_kept && (self.kept_now != self.now || self.kept_chip != self.on_chip) {
            self.has_kept = false;
        }
    }

    /// One line about how pictures are made and how long the last took.
    fn describe(&self, why: &str) -> alloc::string::String {
        let q = self.now;
        let mut with = Vec::new();
        if q.samples == 4 {
            with.push("4 samples a pixel");
        }
        if q.shadows {
            with.push("shadows from the lamp");
        }
        if q.contact {
            with.push("contact shading");
        }
        let ms = |us: u64| us / 1000;
        // (How long the chip's calls took, and how often the picture or its depths were
        // copied back from it: once is the finished picture.)
        let chip = if self.on_chip { alloc::format!(" by the graphics chip ({} ms in its calls, copied back {}x)", ms(self.chip_us), self.chip_back) } else { alloc::string::String::new() };
        alloc::format!(
            "{} {}{} ({}x{}; the last picture {} ms: {} drawing, {} shadows, {} samples into pixels, {} contact shading)",
            why, if with.is_empty() { alloc::string::String::from("plain") } else { with.join(", ") }, chip, self.w, self.h, ms(self.took_us), ms(self.phases_us[0]), ms(self.phases_us[1]), ms(self.phases_us[2]), ms(self.phases_us[3])
        )
    }

    /// Something worth a line in the log, once: how pictures are made after the first few,
    /// and each time that changes.
    pub fn take_note(&mut self) -> Option<alloc::string::String> {
        self.note.take()
    }

    /// A new picture that starts from the kept part, in place of `begin` and `back`. False if
    /// there's none to start from (nothing kept, or how pictures are made has changed since):
    /// draw the part that stays with `begin`, `keep` it, and ask again. Nothing is drawn aside
    /// or averaged (the picture is of things moving).
    pub fn from_kept(&mut self) -> bool {
        self.choose_quality();
        if !self.has_kept || self.kept.len() != self.w * self.h * self.now.samples {
            self.has_kept = false;
            return false;
        }
        self.chip_begin();
        self.back();
        self.aside = (0.0, 0.0);
        self.gather.count = SMOOTH;
        self.triangles = 0;
        self.started = now_us();
        true
    }

    /// The quality this picture is made with.
    pub fn quality_now(&self) -> Quality {
        self.now
    }

    /// A new picture, `w` by `h` pixels. `key` stands for everything that's in it: while
    /// it's the same as last time the picture is drawn a little aside and averaged with
    /// the ones before (smooth edges), and when it changes that starts again.
    pub fn begin(&mut self, w: usize, h: usize, key: u64) {
        self.choose_quality();
        self.full = (w.max(1), h.max(1));
        let (w, h) = if self.halved { (self.full.0.div_ceil(2), self.full.1.div_ceil(2)) } else { self.full };
        let ns = self.now.samples;
        if w != self.w || h != self.h {
            self.w = w;
            self.h = h;
            self.px = vec![0; w * h];
            self.gather = Gather::new(w, h);
            self.has_kept = false;
            self.key = !key;
        }
        if self.work.len() != w * h * ns {
            self.work = vec![0; w * h * ns];
            self.depth = vec![1.0; w * h * ns];
            self.has_kept = false;
        }
        self.still = key == self.key && self.gather.count > 0 && self.gather.count < SMOOTH;
        if key != self.key {
            // (Nothing was added up yet if only one picture of the last was made.)
            if !self.first_waits {
                self.gather.clear();
            }
            self.gather.count = 0;
            self.key = key;
        } else if self.first_waits && self.gather.count < SMOOTH {
            // The same again: the first picture, still in `px`, starts the average.
            self.gather.add_screen(&self.px);
            self.gather.count -= 1;
        }
        self.first_waits = false;
        self.aside = if self.gather.count > 0 { self.gather.aside() } else { (0.0, 0.0) };
        self.chip_begin();
        // (With the chip, the depths are only set here once the processor needs them.)
        if !self.on_chip {
            fill(&mut self.depth, 1.0);
        }
        self.casters.clear();
        self.casters_both.clear();
        self.caster_light = None;
        self.mixed = false;
        self.px_newer = false;
        self.triangles = 0;
        self.started = now_us();
    }

    /// The samples made from `px` after it was drawn on directly.
    fn spread(&mut self) {
        let ns = self.now.samples;
        if ns > 1 && self.px_newer {
            for (i, &p) in self.px.iter().enumerate() {
                self.work[i * ns..i * ns + ns].fill(p);
            }
        }
        self.px_newer = false;
    }

    /// Where things are drawn: the samples (or pixels) and their depth.
    fn target(&mut self) -> Target<'_> {
        self.settle(true, true);
        self.touched(true, true);
        self.spread();
        if self.now.samples == 4 {
            Target::multisampled(self.w, self.h, &mut self.work, Some(&mut self.depth))
        } else {
            Target::new(self.w, self.h, &mut self.work, Some(&mut self.depth))
        }
    }

    /// The picture is done: shadows from the lamp, the samples made into pixels, contact
    /// shading, and averaged with the ones before it if nothing has changed.
    pub fn end(&mut self) {
        // (What the chip drew comes back: the picture, and its depths if the shadows or
        // the contact shading are to be worked out from them.)
        self.settle(true, self.now.shadows || self.now.contact);
        self.spread();
        let t0 = now_us();
        let lamp = (self.now.shadows && !self.mixed && !(self.casters.is_empty() && self.casters_both.is_empty())).then(|| self.lamp());
        let t1 = now_us();
        self.finish(lamp.as_ref());
        if let Some(l) = lamp {
            self.map = l.map;
        }
        let t2 = now_us();
        if self.now.contact {
            self.contact();
        }
        let t3 = now_us();
        self.phases_us = [t0 - self.started, t1 - t0, t2 - t1, t3 - t2];
        // While nothing changes the pictures are averaged; the first of them only once a
        // second one comes (a picture of things moving is never added up at all).
        if self.gather.count == 0 {
            self.gather.count = 1;
            self.first_waits = true;
        } else if self.gather.count < SMOOTH {
            self.gather.add_screen(&self.px);
            self.gather.show_screen(&mut self.px);
        }
        self.took_us = now_us() - self.started;
        self.ended = Some(self.key);
        // (A scene with nothing for the chip, three pictures running: the processor's way
        // again for a while, which has four samples a pixel to give.)
        if self.on_chip {
            self.chip_idle = if self.chip_parts == 0 { self.chip_idle + 1 } else { 0 };
            if self.chip_idle >= 3 {
                (self.chip_idle, self.chip_rest) = (0, 900);
            }
        }
        if self.spoilt {
            // (Part of it was lost with the chip: not a picture to rest on.)
            self.spoilt = false;
            self.ended = None;
            self.gather.count = 0;
            self.first_waits = false;
        }
        self.pictures += 1;
        if self.pictures == 40 && self.note.is_none() {
            self.note = Some(self.describe("pictures with"));
        }
    }

    /// The picture for `key` at this size is done, its edges smoothed as far as they go:
    /// nothing has changed, so it can be shown again as it is instead of drawn.
    pub fn finished(&self, w: usize, h: usize, key: u64) -> bool {
        self.full == (w, h) && self.ended == Some(key) && self.key == key && self.gather.count >= SMOOTH
    }

    /// Another picture of the same would make the edges smoother still.
    pub fn more(&self) -> bool {
        self.gather.count > 0 && self.gather.count < SMOOTH
    }

    /// The picture so far is drawn over; nothing is averaged (for games that never rest).
    pub fn restless(&mut self) {
        self.gather.count = SMOOTH;
    }

    /// Where the camera is, what it looks at, which way is up for it, and how wide it sees
    /// (the whole angle top to bottom, radians).
    pub fn camera(&mut self, eye: V3, at: V3, up: V3, fovy: f32) {
        let dist = math::length(math::sub(at, eye)).max(1e-3);
        self.camera_range(eye, at, up, fovy, dist * 0.05, dist * 12.0);
    }

    /// The same, with the nearest and furthest distances drawn given (a landscape out to its
    /// horizon, and the ground at the viewer's feet).
    pub fn camera_range(&mut self, eye: V3, at: V3, up: V3, fovy: f32, near: f32, far: f32) {
        let aspect = self.full.0 as f32 / self.full.1.max(1) as f32;
        let proj = Mat4::perspective(fovy, aspect, near, far);
        self.view_proj = proj.mul(&Mat4::look_at(eye, at, up));
        self.eye = eye;
        self.forward = math::normalize(math::sub(at, eye));
        self.right = math::normalize(math::cross(self.forward, up));
        self.up = math::cross(self.right, self.forward);
        self.tan_half = real::tanf(fovy / 2.0);
        self.near = near;
        self.far = far;
        self.focus = math::length(math::sub(at, eye)).max(1e-3);
    }

    /// The camera over the table, tilted `tilt` from straight down towards the player (who
    /// sits on the -y side), as near as shows all of a box on the table: `half_w` and
    /// `half_d` each way from `middle`, `height` high. `room` is how much of the picture the
    /// box may take (0.95: nearly all).
    pub fn look_down(&mut self, middle: V3, half_w: f32, half_d: f32, height: f32, tilt: f32, fovy: f32, room: f32) {
        let dir = [0.0, -real::sinf(tilt), real::cosf(tilt)];
        let mut dist = (half_w + half_d) * 2.0 + height;
        for _ in 0..6 {
            self.camera(math::add(middle, math::scale(dir, dist)), middle, [0.0, 1.0, 0.0], fovy);
            let mut most = 0.0f32;
            for k in 0..8 {
                let p = [middle[0] + if k & 1 == 0 { -half_w } else { half_w }, middle[1] + if k & 2 == 0 { -half_d } else { half_d }, middle[2] + if k & 4 == 0 { 0.0 } else { height }];
                if let Some((x, y)) = self.spot(p) {
                    most = most.max((2.0 * x / self.full.0 as f32 - 1.0).abs()).max((2.0 * y / self.full.1 as f32 - 1.0).abs());
                } else {
                    most = most.max(4.0);
                }
            }
            if most <= 0.0 {
                break;
            }
            dist *= (most / room).clamp(0.25, 4.0);
        }
        self.camera(math::add(middle, math::scale(dir, dist)), middle, [0.0, 1.0, 0.0], fovy);
    }

    /// The background: one colour at the top going to another at the bottom.
    pub fn backdrop(&mut self, top: u32, bottom: u32) {
        let (t, b) = (rgb_v(top), rgb_v(bottom));
        let (w, h, ns) = (self.w, self.h, self.now.samples);
        self.px_newer = false;
        // (Whatever waits for the chip is drawn first, for its depths; its colours go.)
        if self.on_chip && self.chip.waiting() {
            self.chip_run(false, false);
        }
        self.touched(true, false);
        let dst = Shared(self.work.as_mut_ptr());
        crate::math::par::run(h.div_ceil(32), &|part| {
            let dst = &dst;
            for y in part * 32..((part + 1) * 32).min(h) {
                let k = y as f32 / h.max(1) as f32;
                let c: [u32; 3] = core::array::from_fn(|i| ((t[i] + (b[i] - t[i]) * k) * 255.0 + 0.5) as u32);
                // SAFETY: each part fills its own rows.
                unsafe { core::slice::from_raw_parts_mut(dst.0.add(y * w * ns), w * ns) }.fill(0xFF00_0000 | c[0] << 16 | c[1] << 8 | c[2]);
            }
        });
    }

    fn viewport(&self) -> Viewport {
        Viewport { x: self.aside.0, y: self.aside.1, w: self.w as f32, h: self.h as f32, min_depth: 0.0, max_depth: 1.0 }
    }

    /// A solid thing's triangles kept (in the world) to cast shadows from the lamp.
    fn cast(&mut self, mesh: &Mesh, model: &Mat4, both: bool) {
        match self.caster_light {
            None => self.caster_light = Some(self.light),
            Some(l) if l != self.light => self.mixed = true,
            _ => {}
        }
        let world: Vec<V3> = mesh.vertices.iter().map(|v| model.point(v.pos)).collect();
        // (A flat sheet, a floor say, shadows nothing above it, and would stretch the map
        // over all of itself.)
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &world {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let size: [f32; 3] = core::array::from_fn(|k| hi[k] - lo[k]);
        let (most, least) = (size[0].max(size[1]).max(size[2]), size[0].min(size[1]).min(size[2]));
        if !(least > most * 1e-4) {
            return;
        }
        let out = if both { &mut self.casters_both } else { &mut self.casters };
        out.extend(mesh.indices.iter().filter_map(|&i| world.get(i as usize).copied()));
    }

    /// A thing put on the stage: `mesh`, moved by `model` (which may turn it and size it
    /// evenly).
    pub fn put(&mut self, mesh: &Mesh, model: &Mat4, look: &Look) {
        if mesh.indices.is_empty() {
            return;
        }
        let vp = self.viewport();
        let solid = look.alpha >= 1.0;
        let pipe = Pipeline { cull: if look.both { Cull::None } else { Cull::Back }, blend: if solid { Blend::Opaque } else { Blend::Alpha }, depth_write: solid, depth_compare: Compare::LessOrEqual, write_alpha: true, ..Pipeline::SOLID };
        if solid && look.glow < 0.5 && self.now.shadows {
            self.cast(mesh, model, look.both);
        }
        // The graphics chip draws all but chrome and pictures with smaller copies.
        if self.on_chip && look.chrome <= 0.0 && self.chip_put(mesh, model, look, false) {
            return;
        }
        let sampler = Sampler::new(Filter::Linear, if look.tile { Address::Repeat } else { Address::ClampToEdge });
        // (Only chrome, and thin things seen from both sides, need the light worked out at
        // every pixel.)
        if look.chrome <= 0.0 && !look.both {
            let (mvp, light, eye, share) = (self.view_proj.mul(model), self.light, self.eye, self.now.shadows);
            macro_rules! matt {
                ($mip:literal) => {
                    Matt::<$mip> { mvp, model: *model, light, eye, colour: rgb_v(look.colour), alpha: look.alpha, picture: look.picture.map(|t| (t, sampler)), ambient: look.ambient, shine: look.shine, glow: look.glow, share, flip: 1.0 }
                };
            }
            // (A picture with smaller copies: sampled by how much it's shrunk on the screen.)
            let st = if look.picture.is_some_and(|t| !t.mips.is_empty()) {
                super::draw(&mut self.target(), &vp, &pipe, &matt!(true), &mesh.vertices, Some(&mesh.indices))
            } else {
                super::draw(&mut self.target(), &vp, &pipe, &matt!(false), &mesh.vertices, Some(&mesh.indices))
            };
            self.triangles += st.triangles;
            return;
        }
        let shader = Surface {
            mvp: self.view_proj.mul(model),
            model: *model,
            light: self.light,
            eye: self.eye,
            colour: rgb_v(look.colour),
            alpha: look.alpha,
            picture: look.picture.map(|t| (t, sampler)),
            ambient: look.ambient,
            shine: look.shine,
            glow: look.glow,
            chrome: look.chrome,
        };
        let st = super::draw(&mut self.target(), &vp, &pipe, &shader, &mesh.vertices, Some(&mesh.indices));
        self.triangles += st.triangles;
    }

    /// A picture laid flat on something (a label, a lamp's light): drawn over what's there
    /// without hiding what comes after, see-through where the picture is.
    pub fn decal(&mut self, mesh: &Mesh, model: &Mat4, look: &Look) {
        if mesh.indices.is_empty() {
            return;
        }
        if self.on_chip && self.chip_put(mesh, model, look, true) {
            return;
        }
        let vp = self.viewport();
        // (No nudge towards the camera, which at these distances would lift it over low
        // things in front: the mesh is given a little above what it lies on.)
        let pipe = Pipeline { cull: Cull::None, blend: if look.glow >= 1.0 && look.alpha < 1.0 { Blend::Add } else { Blend::Alpha }, depth_write: false, depth_compare: Compare::LessOrEqual, write_alpha: true, ..Pipeline::SOLID };
        let shader = Surface {
            mvp: self.view_proj.mul(model),
            model: *model,
            light: self.light,
            eye: self.eye,
            colour: rgb_v(look.colour),
            alpha: look.alpha.min(0.999),
            picture: look.picture.map(|t| (t, Sampler::new(Filter::Linear, if look.tile { Address::Repeat } else { Address::ClampToEdge }))),
            ambient: look.ambient,
            shine: 0.0,
            glow: look.glow.min(1.0),
            chrome: 0.0,
        };
        let st = super::draw(&mut self.target(), &vp, &pipe, &shader, &mesh.vertices, Some(&mesh.indices));
        self.triangles += st.triangles;
    }

    /// The thing's shadow on the table at height `z`: itself flattened along the light,
    /// `dark` from 0 to 1.
    pub fn shadow(&mut self, mesh: &Mesh, model: &Mat4, z: f32, dark: f32) {
        self.flat_shadows(&[(mesh, *model)], z, dark);
    }

    /// Everything drawn so far is behind whatever comes next (the floor, far off: so the
    /// things on it and their shadows needn't be told from it by depth).
    pub fn behind(&mut self) {
        if self.on_chip {
            self.chip.behind();
            return;
        }
        fill(&mut self.depth, 1.0);
    }

    /// The shadows of many things on the floor at height `z`, `dark` from 0 to 1: each
    /// thing (`mesh`, already in its place) flattened along the light, every place in any
    /// of them darkened once (whole solids can be given: their faces overlap in shadow).
    pub fn shadows(&mut self, meshes: &[&Mesh], z: f32, dark: f32) {
        let list: Vec<(&Mesh, Mat4)> = meshes.iter().map(|m| (*m, Mat4::IDENTITY)).collect();
        self.flat_shadows(&list, z, dark);
    }

    /// Shadows on the table: the things flattened along the light onto height `z`, each
    /// sample they fall on (where nothing nearer hides the table) marked with this call's
    /// number, then those samples darkened once. Their lamp light is then taken as gone, so
    /// the shadow map doesn't darken them again.
    fn flat_shadows(&mut self, things: &[(&Mesh, Mat4)], z: f32, dark: f32) {
        if self.light[2] <= 0.05 {
            return;
        }
        let (kx, ky) = (self.light[0] / self.light[2], self.light[1] / self.light[2]);
        let flat = Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [-kx, -ky, 0.0, 0.0], [kx * z, ky * z, z, 1.0]]);
        if self.on_chip && self.chip_shadows(things, &flat, dark) {
            return;
        }
        self.settle(true, true);
        self.touched(true, false);
        self.spread();
        let (w, h, ns) = (self.w, self.h, self.now.samples);
        // (The numbers go on from picture to picture, so the marks needn't be cleared.)
        if self.shade.len() != w * h * ns {
            self.shade = vec![0; w * h * ns];
            self.stamp = 0;
        }
        self.stamp += 1;
        if self.stamp >= 1 << 24 {
            self.shade.fill(0);
            self.stamp = 1;
        }
        let stamp = self.stamp;
        let colour = [((stamp >> 16) & 255) as f32 / 255.0, ((stamp >> 8) & 255) as f32 / 255.0, (stamp & 255) as f32 / 255.0, 1.0];
        let vp = self.viewport();
        // (Only the faces turned to the lamp: for a closed solid their shadows are its whole
        // shadow, the faces turned away fall in the same place again.)
        let pipe = Pipeline { cull: Cull::Back, blend: Blend::Opaque, depth_write: false, depth_compare: Compare::Less, ..Pipeline::SOLID };
        // Which rows and columns they can fall in.
        let (mut x0, mut y0, mut x1, mut y1) = (w as f32, h as f32, 0.0f32, 0.0f32);
        for (m, model) in things {
            if m.indices.is_empty() {
                continue;
            }
            let mvp = self.view_proj.mul(&flat).mul(model);
            for v in &m.vertices {
                let c = mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0]);
                if c[3] <= 1e-6 {
                    (x0, y0, x1, y1) = (0.0, 0.0, w as f32, h as f32);
                    break;
                }
                let (sx, sy) = ((c[0] / c[3] + 1.0) * 0.5 * w as f32 + vp.x, (c[1] / c[3] + 1.0) * 0.5 * h as f32 + vp.y);
                (x0, y0, x1, y1) = (x0.min(sx), y0.min(sy), x1.max(sx), y1.max(sy));
            }
            let shader = Mark { mvp, colour };
            let mut t = if ns == 4 { Target::multisampled(w, h, &mut self.shade, Some(&mut self.depth)) } else { Target::new(w, h, &mut self.shade, Some(&mut self.depth)) };
            self.triangles += super::draw(&mut t, &vp, &pipe, &shader, &m.vertices, Some(&m.indices)).triangles;
        }
        let (x0, x1) = ((x0 - 1.0).max(0.0) as usize, ((x1 + 2.0).max(0.0) as usize).min(w));
        let (y0, y1) = ((y0 - 1.0).max(0.0) as usize, ((y1 + 2.0).max(0.0) as usize).min(h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let keep = ((1.0 - dark.clamp(0.0, 1.0)) * 256.0) as u32;
        let dst = Shared(self.work.as_mut_ptr());
        let shade = &self.shade;
        crate::math::par::run((y1 - y0).div_ceil(16), &|part| {
            let dst = &dst;
            for y in y0 + part * 16..(y0 + (part + 1) * 16).min(y1) {
                for i in (y * w + x0) * ns..(y * w + x1) * ns {
                    if shade[i] & 0xFF_FFFF == stamp {
                        // SAFETY: each part writes only its own rows.
                        unsafe {
                            let p = dst.0.add(i);
                            let c = *p;
                            *p = ((((c & 0x00FF_00FF) * keep) >> 8) & 0x00FF_00FF) | ((((c & 0x0000_FF00) * keep) >> 8) & 0x0000_FF00);
                        }
                    }
                }
            }
        });
    }

    /// Shadows from the lamp on everything solid: the solid things seen from the lamp (their
    /// sides facing away from it, so a lit face never shadows itself) give a map of how far
    /// the light gets (here). Each sample something is drawn at is then found in the world
    /// from its depth, and in the map (`Lamp::hidden`), and where something nearer the lamp
    /// is in the way it loses the lamp's share of its light (`SHADOW` of it; the edges soft).
    fn lamp(&mut self) -> Lamp {
        let l = self.light;
        let f = math::scale(l, -1.0);
        let hint = if l[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let s = math::normalize(math::cross(f, hint));
        let u = math::cross(s, f);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in self.casters.iter().chain(&self.casters_both) {
            let q = [math::dot(*p, s), math::dot(*p, u), math::dot(*p, l)];
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let pad: [f32; 3] = core::array::from_fn(|k| (hi[k] - lo[k]) * 0.01 + 1e-3);
        let (hs, hu, dr) = ((hi[0] - lo[0]) / 2.0 + pad[0], (hi[1] - lo[1]) / 2.0 + pad[1], hi[2] - lo[2] + 2.0 * pad[2]);
        let (sc, uc, dmax) = ((hi[0] + lo[0]) / 2.0, (hi[1] + lo[1]) / 2.0, hi[2] + pad[2]);
        let vp = Mat4([[s[0] / hs, -u[0] / hu, -l[0] / dr, 0.0], [s[1] / hs, -u[1] / hu, -l[1] / dr, 0.0], [s[2] / hs, -u[2] / hu, -l[2] / dr, 0.0], [-sc / hs, uc / hu, dmax / dr, 1.0]]);
        let n = if self.w * self.h > 1_200_000 { 2048 } else { 1024 };
        if self.map.len() != n * n {
            self.map = vec![1.0; n * n];
        } else {
            fill(&mut self.map, 1.0);
        }
        {
            let mut none: [u32; 0] = [];
            let mut t = Target { w: n, h: n, samples: 1, color: &mut none, depth: Some(&mut self.map), hdr: None };
            let view = Viewport { x: 0.0, y: 0.0, w: n as f32, h: n as f32, min_depth: 0.0, max_depth: 1.0 };
            let caster = Caster { vp };
            let back = Pipeline { cull: Cull::Front, ..Pipeline::SOLID };
            super::draw(&mut t, &view, &back, &caster, &self.casters, None);
            super::draw(&mut t, &view, &Pipeline { cull: Cull::None, ..Pipeline::SOLID }, &caster, &self.casters_both, None);
        }
        // From a sample's place and depth to the world: along its line of sight, as far as the
        // depth says (Vulkan's perspective depth undone).
        let (w, h, ns) = (self.w, self.h, self.now.samples);
        let aspect = w as f32 / h as f32;
        let (eye, fwd, right, up, tan) = (self.eye, self.forward, self.right, self.up, self.tan_half);
        let aside = self.aside;
        let offs: &[(i32, i32)] = if ns == 4 { &super::SAMPLES4 } else { &[(0, 0)] };
        let bias = 0.002;
        // Each column's and row's slant of the line of sight (for each sample's place).
        let across: Vec<f32> = (0..w * ns).map(|k| ((k / ns) as f32 + 0.5 + offs[k % ns].0 as f32 / 16.0 - aside.0) / w as f32 * 2.0 - 1.0).map(|v| v * tan * aspect).collect();
        let down: Vec<f32> = (0..h * ns).map(|k| -(((k / ns) as f32 + 0.5 + offs[k % ns].1 as f32 / 16.0 - aside.1) / h as f32 * 2.0 - 1.0) * tan).collect();
        // The map's place (in its pixels) and depth are then the camera's, plus distance times
        // the line of sight, all through the lamp's matrix: worked out for each part once.
        let lin = |v: V3| -> [f32; 3] { let q = vp.transform([v[0], v[1], v[2], 0.0]); [q[0], q[1], q[2]] };
        let at_eye = vp.transform([eye[0], eye[1], eye[2], 1.0]);
        let (mf, mr, mu) = (lin(fwd), lin(right), lin(up));
        let half = 0.5 * n as f32;
        let to_map = |c: [f32; 3]| -> [f32; 3] { [c[0] * half, c[1] * half, c[2]] };
        // The nearest depth in each 8 by 8 of the map, then in each with the eight round it.
        let cells = n / 8;
        let mut own = vec![1.0f32; cells * cells];
        {
            let (map, out) = (&self.map, Shared(own.as_mut_ptr()));
            crate::math::par::run(cells.div_ceil(16), &|part| {
                let out = &out;
                for cj in part * 16..((part + 1) * 16).min(cells) {
                    for ci in 0..cells {
                        let mut least = 1.0f32;
                        for j in cj * 8..cj * 8 + 8 {
                            for &v in &map[j * n + ci * 8..j * n + ci * 8 + 8] {
                                least = least.min(v);
                            }
                        }
                        // SAFETY: each part writes its own rows of cells.
                        unsafe { *out.0.add(cj * cells + ci) = least };
                    }
                }
            });
        }
        let nearest: Vec<f32> = (0..cells * cells)
            .map(|k| {
                let (ci, cj) = (k % cells, k / cells);
                let mut least = 1.0f32;
                for j in cj.saturating_sub(1)..(cj + 2).min(cells) {
                    for i in ci.saturating_sub(1)..(ci + 2).min(cells) {
                        least = least.min(own[j * cells + i]);
                    }
                }
                least
            })
            .collect();
        Lamp {
            map: core::mem::take(&mut self.map),
            n,
            nearest,
            ns,
            across,
            down,
            fwd: to_map(mf),
            right: to_map(mr),
            up: to_map(mu),
            base: [(at_eye[0] + 1.0) * half - 0.5, (at_eye[1] + 1.0) * half - 0.5, at_eye[2] - bias],
            near: self.near,
            far: self.far,
        }
    }

    /// The samples made into the picture's pixels (in linear light, where a pixel's differ),
    /// each sample losing the lamp's share of its light where the lamp is hidden from it. The
    /// samples themselves are left as they were (a kept part gets its shadows each picture).
    fn finish(&mut self, lamp: Option<&Lamp>) {
        let (w, h, ns) = (self.w, self.h, self.now.samples);
        let (work, depth, resolve) = (&self.work, &self.depth, &self.resolve);
        let dst = Shared(self.px.as_mut_ptr());
        let Some(lamp) = lamp else {
            // No shadows: each pixel its sample, or its samples mixed.
            crate::math::par::run(h.div_ceil(16), &|part| {
                let dst = &dst;
                let (a, b) = (part * 16 * w, ((part + 1) * 16).min(h) * w);
                // SAFETY: each part writes only its own rows.
                let out = unsafe { core::slice::from_raw_parts_mut(dst.0.add(a), b - a) };
                if ns == 1 {
                    for (o, &c) in out.iter_mut().zip(&work[a..b]) {
                        *o = c | 0xFF00_0000;
                    }
                } else {
                    for (o, s) in out.iter_mut().zip(work[a * 4..b * 4].chunks_exact(4)) {
                        *o = 0xFF00_0000 | if s[1] == s[0] && s[2] == s[0] && s[3] == s[0] { s[0] } else { resolve.mixed(s) };
                    }
                }
            });
            return;
        };
        let lamp = Some(lamp);
        crate::math::par::run(h.div_ceil(8), &|part| {
            let dst = &dst;
            for y in part * 8..((part + 1) * 8).min(h) {
                for x in 0..w {
                    let base = (y * w + x) * ns;
                    let s = &work[base..base + ns];
                    // (A sample's colour with the lamp's shadow on it.)
                    let lit = |si: usize, k: f32| -> u32 {
                        let c = s[si];
                        let keep = (256.0 * (1.0 - SHADOW * k * (c >> 24) as f32 / 255.0)) as u32;
                        (c & 0xFF00_0000) | ((((c & 0x00FF_00FF) * keep) >> 8) & 0x00FF_00FF) | ((((c & 0x0000_FF00) * keep) >> 8) & 0x0000_FF00)
                    };
                    let hidden = |si: usize| -> f32 {
                        match lamp {
                            Some(l) if s[si] >> 24 != 0 && depth[base + si] < 1.0 => l.hidden(x, y, si, depth[base + si]),
                            _ => 0.0,
                        }
                    };
                    // (A pixel's samples from one fragment, the same colour: one look for all.)
                    let v = if ns == 1 || (s[1] == s[0] && s[2] == s[0] && s[3] == s[0]) {
                        let k = hidden(0);
                        if k > 0.0 { lit(0, k) } else { s[0] }
                    } else if lamp.is_none() {
                        resolve.mixed(s)
                    } else {
                        let mut each = [0u32; 4];
                        let mut last: Option<(f32, f32)> = None;
                        for si in 0..4 {
                            // (Samples at nearly the same depth are on the same thing: one look.)
                            let z = depth[base + si];
                            let k = match last {
                                Some((lz, lk)) if (lz - z).abs() < 2e-5 => lk,
                                _ => hidden(si),
                            };
                            last = Some((z, k));
                            each[si] = if k > 0.0 { lit(si, k) } else { s[si] };
                        }
                        resolve.mixed(&each)
                    };
                    // SAFETY: each part writes only its own rows.
                    unsafe { *dst.0.add(y * w + x) = v | 0xFF00_0000 };
                }
            }
        });
    }

    /// Contact shading: darker where things meet and in corners, where light from the room
    /// reaches less (ambient occlusion from the depth, as games do it). At half the size: each
    /// place's distance from the camera and the way its surface faces (from its neighbours),
    /// then eight places round it within a reach that suits the scene, each counting for how
    /// much it rises above the surface (worked out at every other place only); smoothed over
    /// four by four (only among places at much the same distance), then laid over the picture.
    fn contact(&mut self) {
        let (w, h, ns) = (self.w, self.h, self.now.samples);
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let (near, far) = (self.near, self.far);
        let aspect = w as f32 / h as f32;
        let tan = self.tan_half;
        let aside = self.aside;
        let reach = 0.06 * self.focus;
        let inv_reach = 1.0 / (2.0 * reach);
        let (mut dist, mut raw, mut soft) = core::mem::take(&mut self.contact_buf);
        dist.resize(hw * hh, 0.0);
        raw.resize(hw * hh, 0.0);
        soft.resize(hw * hh, 0.0);
        let depth = &self.depth;
        {
            let out = Shared(dist.as_mut_ptr());
            crate::math::par::run(hh.div_ceil(16), &|part| {
                let out = &out;
                for j in part * 16..((part + 1) * 16).min(hh) {
                    for i in 0..hw {
                        let z = depth[((2 * j).min(h - 1) * w + (2 * i).min(w - 1)) * ns];
                        let d = if z >= 1.0 { 0.0 } else { far * near / (far - z * (far - near)) };
                        // SAFETY: each part writes only its own rows.
                        unsafe { *out.0.add(j * hw + i) = d };
                    }
                }
            });
        }
        // A half-size place in the camera's space: right, up, and away from it.
        let ax: Vec<f32> = (0..hw).map(|i| (((2 * i) as f32 + 0.5 - aside.0) / w as f32 * 2.0 - 1.0) * tan * aspect).collect();
        let by: Vec<f32> = (0..hh).map(|j| -(((2 * j) as f32 + 0.5 - aside.1) / h as f32 * 2.0 - 1.0) * tan).collect();
        let at = |i: i64, j: i64, d: f32| -> V3 { [ax[i as usize] * d, by[j as usize] * d, d] };
        let get = |i: i64, j: i64| -> f32 { if i < 0 || j < 0 || i >= hw as i64 || j >= hh as i64 { 0.0 } else { dist[j as usize * hw + i as usize] } };
        const TAPS: [f32; 8] = [0.3, 0.62, 0.45, 0.92, 0.36, 0.78, 0.54, 1.0];
        // Each place's eight directions, turned by one of 16 angles (four by four places).
        let dirs: [[(f32, f32); 8]; 16] = core::array::from_fn(|t| core::array::from_fn(|k| {
            let ang = t as f32 * (core::f32::consts::TAU / 16.0) + k as f32 * core::f32::consts::FRAC_PI_4;
            (real::cosf(ang) * TAPS[k], real::sinf(ang) * TAPS[k])
        }));
        {
            let out = Shared(raw.as_mut_ptr());
            crate::math::par::run(hh.div_ceil(8), &|part| {
                let out = &out;
                for j in (part * 8) as i64..(((part + 1) * 8).min(hh)) as i64 {
                    for i in 0..hw as i64 {
                        // (Every other place, like a chessboard's black squares: the
                        // smoothing after spreads them over the rest.)
                        if (i + j) & 1 != 0 {
                            // SAFETY: each part writes only its own rows.
                            unsafe { *out.0.add(j as usize * hw + i as usize) = -1.0 };
                            continue;
                        }
                        let d = get(i, j);
                        let mut a = 0.0;
                        if d > 0.0 {
                            let p = at(i, j, d);
                            // The surface's way: towards the nearer neighbour each way.
                            let side = |a: i64, b: i64, c: i64, e: i64| -> Option<V3> {
                                let (da, db) = (get(a, b), get(c, e));
                                let pick = match (da > 0.0, db > 0.0) {
                                    (true, true) => if (da - d).abs() <= (db - d).abs() { 0 } else { 1 },
                                    (true, false) => 0,
                                    (false, true) => 1,
                                    _ => return None,
                                };
                                Some(if pick == 0 { math::sub(at(a, b, da), p) } else { math::sub(p, at(c, e, db)) })
                            };
                            if let (Some(sx), Some(sy)) = (side(i + 1, j, i - 1, j), side(i, j + 1, i, j - 1)) {
                                let nrm = math::cross(sx, sy);
                                let mut nrm = math::scale(nrm, 1.0 / crate::math::f4::sqrt1(math::dot(nrm, nrm)).max(1e-20));
                                if math::dot(nrm, p) > 0.0 {
                                    nrm = math::scale(nrm, -1.0);
                                }
                                let r = (reach * hh as f32 / (2.0 * tan * d)).clamp(1.5, 24.0);
                                for &(cx, cy) in &dirs[((i & 3) * 4 + (j & 3)) as usize] {
                                    let (ti, tj) = (i + floor(cx * r + 0.5) as i64, j + floor(cy * r + 0.5) as i64);
                                    let dt = get(ti, tj);
                                    if dt <= 0.0 {
                                        continue;
                                    }
                                    let v = math::sub(at(ti, tj, dt), p);
                                    let len = crate::math::f4::sqrt1(math::dot(v, v));
                                    if len < 1e-6 || len > 2.0 * reach {
                                        continue;
                                    }
                                    a += (math::dot(nrm, v) / len - 0.15).max(0.0) * (1.0 - len * inv_reach);
                                }
                                a = (a / 8.0 / 0.85).min(1.0);
                            }
                        }
                        // SAFETY: each part writes only its own rows.
                        unsafe { *out.0.add(j as usize * hw + i as usize) = a };
                    }
                }
            });
        }
        {
            let raw = &raw;
            let out = Shared(soft.as_mut_ptr());
            crate::math::par::run(hh.div_ceil(16), &|part| {
                let out = &out;
                for j in (part * 16) as i64..(((part + 1) * 16).min(hh)) as i64 {
                    for i in 0..hw as i64 {
                        let d = get(i, j);
                        let (mut sum, mut n) = (0.0, 0.0);
                        if d > 0.0 {
                            for b in j - 1..j + 3 {
                                for a in i - 1..i + 3 {
                                    let dt = get(a, b);
                                    if dt > 0.0 && (dt - d).abs() < 0.05 * d {
                                        let v = raw[b as usize * hw + a as usize];
                                        if v >= 0.0 {
                                            sum += v;
                                            n += 1.0;
                                        }
                                    }
                                }
                            }
                        }
                        // SAFETY: each part writes only its own rows.
                        unsafe { *out.0.add(j as usize * hw + i as usize) = if n > 0.0 { sum / n } else { 0.0 } };
                    }
                }
            });
        }
        {
            let soft = &soft;
            let dst = Shared(self.px.as_mut_ptr());
            crate::math::par::run(h.div_ceil(16), &|part| {
                let dst = &dst;
                for y in part * 16..((part + 1) * 16).min(h) {
                    for x in 0..w {
                        let a = soft[(y / 2) * hw + x / 2];
                        if a > 0.0 {
                            let keep = (256.0 * (1.0 - CONTACT * a)) as u32;
                            // SAFETY: each part writes only its own rows.
                            unsafe {
                                let p = dst.0.add(y * w + x);
                                let c = *p;
                                *p = (c & 0xFF00_0000) | ((((c & 0x00FF_00FF) * keep) >> 8) & 0x00FF_00FF) | ((((c & 0x0000_FF00) * keep) >> 8) & 0x0000_FF00);
                            }
                        }
                    }
                }
            });
        }
        self.contact_buf = (dist, raw, soft);
    }

    // ---- the graphics chip's part (`chip`) ----------------------------------------------

    /// A new picture: nothing waits for the chip, nothing is on it.
    fn chip_begin(&mut self) {
        self.chip_us = 0;
        self.chip_back = 0;
        self.chip_parts = 0;
        if self.on_chip {
            self.chip.begin();
        }
    }

    /// The job that's waiting given to the chip; `colour` and `depth`: brought back too.
    /// If the chip can't, the processor draws from here on (this picture has lost what
    /// waited, and is drawn again).
    fn chip_run(&mut self, colour: bool, depth: bool) {
        use super::chip::{Colour, Deep};
        let t0 = now_us();
        let was = (self.chip.colour, self.chip.depth);
        self.chip_parts += (self.chip.parts.len() / super::chip::PART) as u32;
        let ok = self.chip.run(self.w, self.h, &mut self.work, &mut self.depth, colour, depth);
        self.chip_us += now_us() - t0;
        if (self.chip.colour == Colour::Both && was.0 != Colour::Both) || (self.chip.depth == Deep::Both && was.1 != Deep::Both) {
            self.chip_back += 1;
        }
        if !ok {
            self.on_chip = false;
            self.spoilt = true;
            self.chip_rest = u32::MAX;
            if matches!(was.1, Deep::Far | Deep::There) {
                fill(&mut self.depth, 1.0);
            }
        }
    }

    /// The processor is about to read the picture (`colour`) or the depths (`depth`): what
    /// the chip has of them that's newer is brought back first.
    fn settle(&mut self, colour: bool, depth: bool) {
        use super::chip::{Colour, Deep};
        if !self.on_chip {
            return;
        }
        if self.chip.waiting() || (colour && self.chip.colour == Colour::There) || (depth && self.chip.depth == Deep::There) {
            self.chip_run(colour, depth);
        }
        if self.on_chip && depth && self.chip.depth == Deep::Far {
            fill(&mut self.depth, 1.0);
            self.chip.depth = Deep::HereFar;
        }
    }

    /// The processor has drawn on the picture, or changed the depths: its are the latest.
    fn touched(&mut self, colour: bool, depth: bool) {
        use super::chip::{Colour, Deep};
        if !self.on_chip {
            return;
        }
        if colour {
            self.chip.colour = Colour::Here;
        }
        if depth {
            self.chip.depth = Deep::Here;
        }
    }

    /// A thing for the chip: its corners worked out here (the light at each, on every
    /// core), its triangles left to the chip. `decal`: a label, laid over or added. False:
    /// the chip can't draw this one (the processor does).
    fn chip_put(&mut self, mesh: &Mesh, model: &Mat4, look: &Look, decal: bool) -> bool {
        use super::chip::{how, Opacity, Queue, CORNER, MOST_CORNERS, MOST_INDICES};
        if look.picture.is_some_and(|t| !t.mips.is_empty()) {
            return false;
        }
        let both = decal || look.both;
        let sides = if both { 2 } else { 1 };
        // (At most: every corner, and nine more for each triangle the view's edge cuts.)
        let (most_corners, most_indices) = (sides * (mesh.vertices.len() + mesh.indices.len() * 3), sides * mesh.indices.len() * 7);
        if most_corners > MOST_CORNERS || most_indices > MOST_INDICES {
            return false;
        }
        if !self.chip.fits(most_corners, most_indices, 4, 2) {
            self.chip_run(false, false);
            if !self.on_chip {
                return false;
            }
        }
        let (picture, holes) = match look.picture {
            Some(t) => match self.chip.picture(t) {
                Some(p) => p,
                None => return false,
            },
            None => (0, false),
        };
        let solid = !decal && look.alpha >= 1.0;
        // (A solid thing whose picture has holes, on a chip that can't leave them out.)
        if solid && holes && super::chip::able() & super::chip::can::HOLES == 0 {
            return false;
        }
        let alpha = if decal { look.alpha.min(0.999) } else { look.alpha };
        let glow = if decal { look.glow.min(1.0) } else { look.glow };
        let shine = if decal { 0.0 } else { look.shine };
        // The light picture's rows: the thing's colour (its opacity the lamp's share of the
        // light, or how solid it is), and white for the highlight.
        let opacity = if !solid {
            Opacity::Plain(alpha)
        } else if self.now.shadows && !holes {
            Opacity::Share { ambient: look.ambient, glow }
        } else {
            Opacity::Plain(1.0)
        };
        let row = Queue::down(self.chip.row(look.colour, opacity));
        // (A see-through picture's highlight would show where the picture is clear: left out.)
        let highlight = shine > 0.0 && (solid || look.picture.is_none());
        let white = if highlight { Queue::down(self.chip.row(0xFF_FFFF, Opacity::Plain(if solid { 1.0 } else { alpha }))) } else { 0.0 };
        let filter = match look.picture {
            Some(_) if look.tile => how::LINEAR | how::REPEAT,
            Some(_) => how::LINEAR,
            None => 0,
        };
        let main = filter
            | if solid {
                how::COPY | how::SOLID | if holes { how::CUTOUT } else { 0 }
            } else if decal && look.glow >= 1.0 && look.alpha < 1.0 {
                how::ADD | how::SEEN
            } else {
                how::OVER | how::SEEN
            };
        let vp = self.viewport();
        let (mvp, light, eye) = (self.view_proj.mul(model), self.light, self.eye);
        for side in 0..sides {
            let matt = Matt::<false> { mvp, model: *model, light, eye, colour: [1.0; 3], alpha, picture: None, ambient: look.ambient, shine, glow, share: false, flip: if side == 0 { 1.0 } else { -1.0 } };
            let pipe = Pipeline { cull: if side == 0 { Cull::Back } else { Cull::Front }, ..Pipeline::SOLID };
            let (base, first) = (self.chip.corners.len() / CORNER, self.chip.indices.len());
            let (corners, indices) = (&mut self.chip.corners, &mut self.chip.indices);
            let seen = super::assemble(
                &vp,
                &pipe,
                &matt,
                &mesh.vertices,
                &mesh.indices,
                &mut |at, var| {
                    let (q, v) = (at[3], &var[0]);
                    corners.extend_from_slice(&[at[0], at[1], at[2], v[0] * q, v[1] * q, q, Queue::along(v[2]) * q, row * q, q, Queue::along(v[3]) * q, white * q, q]);
                },
                &mut |t, _| indices.extend_from_slice(&t),
            );
            self.triangles += seen;
            let count = self.chip.indices.len() - first;
            self.chip.part(picture, main, 0, first, count, base);
            if highlight {
                self.chip.part(0, if solid { how::ADD | how::SAME } else { how::ADD_OVER | how::SEEN } | how::HIGHLIGHT, 0, first, count, base);
            }
        }
        true
    }

    /// Shadows on the table for the chip: each thing flattened along the light (`flat`),
    /// black laid over by `dark`, every pixel once (the chip's marks). False: this chip
    /// keeps no marks (the processor does them).
    fn chip_shadows(&mut self, things: &[(&Mesh, Mat4)], flat: &Mat4, dark: f32) -> bool {
        use super::chip::{can, how, Opacity, Queue, CORNER, MOST_CORNERS, MOST_INDICES};
        if super::chip::able() & can::MARKS == 0 {
            return false;
        }
        let (corners, indices): (usize, usize) = things.iter().fold((0, 0), |(c, i), (m, _)| (c + m.vertices.len() + m.indices.len() * 3, i + m.indices.len() * 7));
        if corners > MOST_CORNERS || indices > MOST_INDICES {
            return false;
        }
        if !self.chip.fits(corners, indices, things.len(), 2) {
            self.chip_run(false, false);
        }
        let mark = match self.chip.next_mark() {
            Some(m) => m,
            None => {
                // (The numbers have run out: what waits is drawn, and they start again.)
                self.chip_run(false, false);
                self.chip.marks_again();
                self.chip.next_mark().unwrap_or(1)
            }
        };
        if !self.on_chip {
            return false;
        }
        let row = Queue::down(self.chip.row(0, Opacity::Plain(dark.clamp(0.0, 1.0))));
        let vp = self.viewport();
        // (Only the faces turned to the lamp, as the processor's way has it.)
        let pipe = Pipeline { cull: Cull::Back, ..Pipeline::SOLID };
        let along = Queue::along(1.0);
        for (m, model) in things {
            if m.indices.is_empty() {
                continue;
            }
            let shader = Mark { mvp: self.view_proj.mul(flat).mul(model), colour: [0.0; 4] };
            let (base, first) = (self.chip.corners.len() / CORNER, self.chip.indices.len());
            let (corners, indices) = (&mut self.chip.corners, &mut self.chip.indices);
            self.triangles += super::assemble(&vp, &pipe, &shader, &m.vertices, &m.indices, &mut |at, _| corners.extend_from_slice(&[at[0], at[1], at[2], 0.0, 0.0, at[3], along * at[3], row * at[3], at[3], 0.0, 0.0, at[3]]), &mut |t, _| indices.extend_from_slice(&t));
            let count = self.chip.indices.len() - first;
            self.chip.part(0, how::SHADE | how::NEARER, mark, first, count, base);
        }
        true
    }

    /// What's drawn so far is the part that stays: `back` starts later pictures from it.
    /// (After `end` with plain pictures, the finished picture is kept, edges averaged and
    /// all; otherwise the samples as they are, shadows and contact shading still to come.)
    pub fn keep(&mut self) {
        self.settle(true, true);
        self.spread();
        self.kept_now = self.now;
        self.kept_chip = self.on_chip;
        if self.now == Quality::PLAIN && self.ended == Some(self.key) {
            self.kept.clone_from(&self.px);
        } else {
            self.kept.clone_from(&self.work);
        }
        self.kept_depth.clone_from(&self.depth);
        self.kept_casters = (self.casters.clone(), self.casters_both.clone(), self.caster_light, self.mixed);
        self.has_kept = true;
    }

    /// Start again from the kept part (false if there's none of this size: draw it all).
    pub fn back(&mut self) -> bool {
        if !self.has_kept || self.kept.len() != self.work.len() {
            return false;
        }
        if self.on_chip && self.chip.waiting() {
            self.chip_run(false, false);
        }
        self.work.copy_from_slice(&self.kept);
        self.depth.copy_from_slice(&self.kept_depth);
        self.touched(true, true);
        self.casters.clone_from(&self.kept_casters.0);
        self.casters_both.clone_from(&self.kept_casters.1);
        (self.caster_light, self.mixed) = (self.kept_casters.2, self.kept_casters.3);
        self.px_newer = false;
        true
    }

    /// Nothing is kept any more, and the averaging of pictures starts again.
    pub fn forget(&mut self) {
        self.has_kept = false;
        self.gather.clear();
        self.first_waits = false;
    }

    /// What's drawn from now on is drawn where it is, not a fraction of a pixel aside (the
    /// moving things over a kept picture).
    pub fn steady(&mut self) {
        self.aside = (0.0, 0.0);
    }

    /// Where a place in the world is in the picture (pixels), if it's in front of the
    /// camera.
    pub fn spot(&self, p: V3) -> Option<(f32, f32)> {
        let c = self.view_proj.transform([p[0], p[1], p[2], 1.0]);
        if c[3] <= 1e-6 {
            return None;
        }
        Some(((c[0] / c[3] + 1.0) * 0.5 * self.full.0 as f32, (c[1] / c[3] + 1.0) * 0.5 * self.full.1 as f32))
    }

    /// The line of sight through a pixel: where it starts, and its direction (one long).
    pub fn ray(&self, x: f32, y: f32) -> (V3, V3) {
        let aspect = self.full.0 as f32 / self.full.1.max(1) as f32;
        let nx = (2.0 * x / self.full.0.max(1) as f32 - 1.0) * self.tan_half * aspect;
        let ny = (1.0 - 2.0 * y / self.full.1.max(1) as f32) * self.tan_half;
        let d = math::normalize(math::add(self.forward, math::add(math::scale(self.right, nx), math::scale(self.up, ny))));
        (self.eye, d)
    }

    /// Where a pixel's line of sight meets the flat surface through `p` that faces the
    /// camera (to move a thing about at the depth it was picked up at).
    pub fn facing_point(&self, x: f32, y: f32, p: V3) -> V3 {
        let (o, d) = self.ray(x, y);
        let along = math::dot(d, self.forward);
        if along.abs() < 1e-6 {
            return p;
        }
        let t = math::dot(math::sub(p, o), self.forward) / along;
        math::add(o, math::scale(d, t))
    }

    /// Where a pixel's line of sight meets the level `z`.
    pub fn on_table(&self, x: f32, y: f32, z: f32) -> Option<V3> {
        let (o, d) = self.ray(x, y);
        if d[2].abs() < 1e-6 {
            return None;
        }
        let t = (z - o[2]) / d[2];
        (t > 0.0).then(|| math::add(o, math::scale(d, t)))
    }

    /// The picture, onto a screen of pixels `cw` by `ch`, its top left corner at (x, y); each
    /// pixel's top byte `mark`.
    pub fn show_into(&self, px: &mut [u32], cw: usize, ch: usize, x: i32, y: i32, mark: u32) {
        if self.full != (self.w, self.h) {
            return self.show_enlarged(px, cw, ch, x, y, mark);
        }
        for row in 0..self.h {
            let sy = y + row as i32;
            if sy < 0 || sy as usize >= ch {
                continue;
            }
            let (x0, x1) = (x.max(0), (x + self.w as i32).min(cw as i32));
            if x1 <= x0 {
                continue;
            }
            let from = row * self.w + (x0 - x) as usize;
            let to = sy as usize * cw + x0 as usize;
            let n = (x1 - x0) as usize;
            for (o, &p) in px[to..to + n].iter_mut().zip(&self.px[from..from + n]) {
                *o = (p & 0x00FF_FFFF) | mark;
            }
        }
    }

    /// The same, drawn at half the size: each pixel shown is nine parts the nearest one
    /// drawn, three each the next nearest beside it and above or below, and one the fourth.
    fn show_enlarged(&self, px: &mut [u32], cw: usize, ch: usize, x: i32, y: i32, mark: u32) {
        let (cw_, ch_) = (cw as i32, (px.len() / cw.max(1)).min(ch) as i32);
        let (x0, x1) = (x.max(0), (x + self.full.0 as i32).min(cw_));
        let (y0, y1) = (y.max(0), (y + self.full.1 as i32).min(ch_));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let near = |at: usize, n: usize| (at / 2, if at % 2 == 0 { (at / 2).saturating_sub(1) } else { (at / 2 + 1).min(n - 1) });
        const PART: usize = 16;
        let rows = (y1 - y0) as usize;
        let out = Shared(px.as_mut_ptr());
        crate::math::par::run(rows.div_ceil(PART), &|i| {
            let out = &out;
            for row in i * PART..((i + 1) * PART).min(rows) {
                let (r0, r1) = near((y0 - y) as usize + row, self.h);
                let (a, b) = (&self.px[r0 * self.w..(r0 + 1) * self.w], &self.px[r1 * self.w..(r1 + 1) * self.w]);
                // SAFETY: each part writes its own rows, within the screen (cut to it above).
                let to = unsafe { core::slice::from_raw_parts_mut(out.0.add((y0 as usize + row) * cw + x0 as usize), (x1 - x0) as usize) };
                for (k, o) in to.iter_mut().enumerate() {
                    let (c0, c1) = near((x0 - x) as usize + k, self.w);
                    // (Red and blue in one sum, green in another: sixteen parts of 8 bits fit.)
                    let mix = |s: u32| {
                        let of = |p: u32| (p >> s) & 0x00FF_00FF;
                        ((of(a[c0]) * 9 + (of(a[c1]) + of(b[c0])) * 3 + of(b[c1]) + 0x0008_0008) >> 4) & 0x00FF_00FF
                    };
                    *o = mix(0) | (mix(8) & 0xFF) << 8 | mark;
                }
            }
        });
    }

    /// The finished picture.
    pub fn pixels(&self) -> &[u32] {
        &self.px
    }

    /// The picture so far, `w` by `h`, to draw on directly (stars, say, before anything
    /// else). With samples, what's drawn so far is made into pixels for it first, and the
    /// samples are made from them again before anything more is drawn.
    /// (`w` by `h` is the size drawn at: a scene that uses this may not be halved,
    /// `may_halve`.)
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        self.settle(true, false);
        self.touched(true, false);
        if self.now.samples == 1 {
            return &mut self.work;
        }
        if !self.px_newer {
            self.resolve.pixels(self.w, self.h, self.now.samples, &self.work, &mut self.px);
            self.px_newer = true;
        }
        &mut self.px
    }

    /// The camera's right, up and forward (each one long): for things turned to face it.
    pub fn axes(&self) -> (V3, V3, V3) {
        (self.right, self.up, self.forward)
    }

    /// The camera's view and projection together (world to clip space).
    pub fn view_proj(&self) -> Mat4 {
        self.view_proj
    }

    /// Triangles drawn with a shader of the scene's own (water, a coat's pattern), with the
    /// smooth-edges nudge and the depth buffer the stage's things are drawn with.
    pub fn draw<S: Shader>(&mut self, shader: &S, pipe: &Pipeline, vertices: &[S::Vertex], indices: Option<&[u32]>) {
        let vp = self.viewport();
        let st = super::draw(&mut self.target(), &vp, pipe, shader, vertices, indices);
        self.triangles += st.triangles;
    }
}

/// Runs of pixels (the quick way the stage's own shaders colour them, four at a time)
/// against the pixel-by-pixel way, on a small scene, plain and with everything: at start-up,
/// before anything is drawn. If the two pictures differ by more than rounding (a processor
/// whose vector instructions this wasn't tried on), runs are switched off for good and what
/// was found is returned: the most a colour part differed (of 255), and how many pixels
/// differed by more than 2.
pub fn check_runs() -> Result<(), (u32, usize)> {
    let (w, h) = (96usize, 64usize);
    let pattern: Vec<u32> = (0..16 * 16u32).map(|i| 0xFF00_0000 | ((i * 37) % 256) << 16 | ((i * 91) % 256) << 8 | (i * 13) % 256).collect();
    let (far, near) = (Texture::new(16, 16, pattern.clone()).with_mips(), Texture::new(16, 16, pattern));
    let (floor, big, small) = (plate(8.0, 6.0), block(1.5, 1.5, 1.0, 0.1), block(1.0, 1.0, 0.6, 0.1));
    let draw = |runs: bool, q: Quality| -> Vec<u32> {
        super::use_runs(runs);
        let mut st = Stage::new();
        st.use_chip = false;
        st.quality = q;
        st.auto_quality = false;
        st.begin(w, h, 1);
        st.restless();
        st.backdrop(0xFF30_3840, 0xFF10_1418);
        st.look_down([0.0, 0.0, 0.0], 3.0, 2.0, 1.0, 0.5, 0.6, 0.95);
        st.put(&floor, &Mat4::IDENTITY, &Look::with(&far).tiled());
        st.put(&big, &Mat4::translate([-1.0, 0.0, 0.0]), &Look::plain(0xFF40_70C0).shiny(0.5));
        st.put(&small, &Mat4::translate([1.2, 0.3, 0.0]), &Look::with(&near));
        st.shadows(&[&small], 0.003, 0.4);
        st.end();
        core::mem::take(&mut st.px)
    };
    let (mut worst, mut over) = (0u32, 0usize);
    for q in [Quality::PLAIN, Quality::BEST] {
        let (a, b) = (draw(true, q), draw(false, q));
        for (x, y) in a.iter().zip(&b) {
            let d = (0..3).map(|k| ((x >> (k * 8)) & 255).abs_diff((y >> (k * 8)) & 255)).max().unwrap_or(0);
            worst = worst.max(d);
            over += (d > 2) as usize;
        }
    }
    let ok = worst <= 4 && over < w * h / 100;
    super::use_runs(ok);
    if ok { Ok(()) } else { Err((worst, over)) }
}

/// Where a rigid body is and how it's turned (`math::rigid3`'s place and matrix), as the
/// matrix that puts a mesh there.
pub fn pose(pos: [f64; 3], m: &[[f64; 3]; 3]) -> Mat4 {
    Mat4([[m[0][0] as f32, m[1][0] as f32, m[2][0] as f32, 0.0], [m[0][1] as f32, m[1][1] as f32, m[2][1] as f32, 0.0], [m[0][2] as f32, m[1][2] as f32, m[2][2] as f32, 0.0], [pos[0] as f32, pos[1] as f32, pos[2] as f32, 1.0]])
}


// ---- shapes ---------------------------------------------------------------------------------------

/// Many things of one look gathered into one mesh, each moved to its place.
#[derive(Default)]
pub struct Batch {
    pub mesh: Mesh,
}

impl Batch {
    pub fn clear(&mut self) {
        self.mesh.vertices.clear();
        self.mesh.indices.clear();
    }

    /// `m` moved by `model`.
    pub fn add(&mut self, m: &Mesh, model: &Mat4) {
        self.add_part(m, model, [0.0, 0.0, 1.0, 1.0]);
    }

    /// `m` moved by `model`, its picture the part `part` of the sheet (left, top, right,
    /// bottom, each from 0 to 1).
    pub fn add_part(&mut self, m: &Mesh, model: &Mat4, part: [f32; 4]) {
        let base = self.mesh.vertices.len() as u32;
        for v in &m.vertices {
            self.mesh.vertices.push(Vertex { pos: model.point(v.pos), normal: math::normalize(model.direction(v.normal)), uv: [part[0] + (part[2] - part[0]) * v.uv[0], part[1] + (part[3] - part[1]) * v.uv[1]] });
        }
        self.mesh.indices.extend(m.indices.iter().map(|i| i + base));
    }
}

fn quad(m: &mut Mesh, p: [V3; 4], uv: [[f32; 2]; 4]) {
    let n = math::normalize(math::cross(math::sub(p[1], p[0]), math::sub(p[2], p[0])));
    let base = m.vertices.len() as u32;
    for k in 0..4 {
        m.vertices.push(Vertex { pos: p[k], normal: n, uv: uv[k] });
    }
    m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// A flat rectangle on the table (z = 0), facing up, its middle at the origin: its picture
/// the right way up seen from the -y side.
pub fn plate(w: f32, d: f32) -> Mesh {
    let mut m = Mesh::default();
    let (x, y) = (w / 2.0, d / 2.0);
    quad(&mut m, [[-x, -y, 0.0], [x, -y, 0.0], [x, y, 0.0], [-x, y, 0.0]], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
    m
}

/// A block standing on the table, `w` by `d` and `h` high, its top edges cut off by
/// `bevel`. The top shows the whole picture; the sides show the picture's top left corner
/// (so a sheet's part with a plain border gives plain sides).
pub fn block(w: f32, d: f32, h: f32, bevel: f32) -> Mesh {
    let mut m = Mesh::default();
    let (x, y) = (w / 2.0, d / 2.0);
    let b = bevel.min(x).min(y).min(h).max(0.0);
    let (tx, ty) = (x - b, y - b);
    let corner = [[0.0, 0.0]; 4];
    // The top.
    quad(&mut m, [[-tx, -ty, h], [tx, -ty, h], [tx, ty, h], [-tx, ty, h]], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
    // Each side: the slope down from the top, then the wall.
    let ring = |z: f32, ex: f32, ey: f32| [[-ex, -ey, z], [ex, -ey, z], [ex, ey, z], [-ex, ey, z]];
    let (top, mid, low) = (ring(h, tx, ty), ring(h - b, x, y), ring(0.0, x, y));
    for k in 0..4 {
        let j = (k + 1) % 4;
        if b > 0.0 {
            quad(&mut m, [mid[k], mid[j], top[j], top[k]], corner);
        }
        quad(&mut m, [low[k], low[j], mid[j], mid[k]], corner);
    }
    // And underneath (seen when it's thrown in the air).
    quad(&mut m, [low[3], low[2], low[1], low[0]], corner);
    m
}

/// A round thing standing on the table: radius `r0` at the bottom and `r1` at the top, `h`
/// high, `n` sides, with a lid (the picture on the lid).
pub fn drum(r0: f32, r1: f32, h: f32, n: u32) -> Mesh {
    let n = n.max(3);
    let mut m = Mesh::default();
    let slope = (r0 - r1) / h.max(1e-6);
    for i in 0..=n {
        let a = i as f32 / n as f32 * core::f32::consts::TAU;
        let (s, c) = (real::sinf(a), real::cosf(a));
        let normal = math::normalize([c, s, slope]);
        m.vertices.push(Vertex { pos: [r0 * c, r0 * s, 0.0], normal, uv: [0.0, 0.0] });
        m.vertices.push(Vertex { pos: [r1 * c, r1 * s, h], normal, uv: [0.0, 0.0] });
    }
    for i in 0..n {
        let k = i * 2;
        m.indices.extend_from_slice(&[k, k + 2, k + 3, k, k + 3, k + 1]);
    }
    // The lid.
    let centre = m.vertices.len() as u32;
    m.vertices.push(Vertex { pos: [0.0, 0.0, h], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.5] });
    for i in 0..=n {
        let a = i as f32 / n as f32 * core::f32::consts::TAU;
        let (s, c) = (real::sinf(a), real::cosf(a));
        m.vertices.push(Vertex { pos: [r1 * c, r1 * s, h], normal: [0.0, 0.0, 1.0], uv: [0.5 + 0.5 * c, 0.5 - 0.5 * s] });
    }
    for i in 0..n {
        m.indices.extend_from_slice(&[centre, centre + 1 + i, centre + 2 + i]);
    }
    m
}

/// An outline on the table (anticlockwise seen from above, bulging outwards everywhere)
/// pulled up to `h`: walls, and a lid.
pub fn prism(outline: &[[f32; 2]], h: f32) -> Mesh {
    let mut m = Mesh::default();
    let n = outline.len();
    if n < 3 {
        return m;
    }
    for k in 0..n {
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        quad(&mut m, [[a[0], a[1], 0.0], [b[0], b[1], 0.0], [b[0], b[1], h], [a[0], a[1], h]], [[0.0, 0.0]; 4]);
    }
    let base = m.vertices.len() as u32;
    for p in outline {
        m.vertices.push(Vertex { pos: [p[0], p[1], h], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
    }
    for k in 1..n as u32 - 1 {
        m.indices.extend_from_slice(&[base, base + k, base + k + 1]);
    }
    m
}

/// A bar with round ends lying on the table from `a` to `b`: `ra` and `rb` the ends' radii,
/// `h` high (a flipper, a rail, a rubber).
pub fn bar(a: [f32; 2], b: [f32; 2], ra: f32, rb: f32, h: f32) -> Mesh {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = real::sqrtf(d[0] * d[0] + d[1] * d[1]).max(1e-6);
    let along = real::atan2f(d[1], d[0]);
    // (The two circles' outer tangents meet them this far round from straight across.)
    let lean = real::asinf(((ra - rb) / l).clamp(-1.0, 1.0));
    let mut outline = Vec::new();
    let steps = 8;
    for i in 0..=steps {
        let t = along + core::f32::consts::FRAC_PI_2 - lean + (core::f32::consts::PI + 2.0 * lean) * i as f32 / steps as f32;
        outline.push([a[0] + ra * real::cosf(t), a[1] + ra * real::sinf(t)]);
    }
    for i in 0..=steps {
        let t = along - core::f32::consts::FRAC_PI_2 + lean + (core::f32::consts::PI - 2.0 * lean) * i as f32 / steps as f32;
        outline.push([b[0] + rb * real::cosf(t), b[1] + rb * real::sinf(t)]);
    }
    prism(&outline, h)
}

/// A card lying on the table, face up: `w` by `d`, `t` thick, its corners rounded by `r`.
/// `face` and `back` are their parts of the sheet of pictures (left, top, right, bottom);
/// the edge all round shows the sheet at `edge` (a white place on it).
pub fn card(w: f32, d: f32, t: f32, r: f32, face: [f32; 4], back: [f32; 4], edge: [f32; 2]) -> Mesh {
    let mut m = Mesh::default();
    let (x, y) = (w / 2.0, d / 2.0);
    let r = r.min(x).min(y);
    // The outline: four rounded corners, anticlockwise.
    let mut out: Vec<[f32; 2]> = Vec::new();
    let steps = 4;
    for (cx, cy, a0) in [(x - r, y - r, 0.0f32), (-x + r, y - r, 0.25), (-x + r, -y + r, 0.5), (x - r, -y + r, 0.75)] {
        for i in 0..=steps {
            let a = (a0 + 0.25 * i as f32 / steps as f32) * core::f32::consts::TAU;
            out.push([cx + r * real::cosf(a), cy + r * real::sinf(a)]);
        }
    }
    let n = out.len() as u32;
    // The face (z = t, its picture upright seen from -y) and the back (z = 0, facing down,
    // upright when the card is turned over about its long axis).
    let top = m.vertices.len() as u32;
    for p in &out {
        let (u, v) = ((p[0] + x) / w, (y - p[1]) / d);
        m.vertices.push(Vertex { pos: [p[0], p[1], t], normal: [0.0, 0.0, 1.0], uv: [face[0] + (face[2] - face[0]) * u, face[1] + (face[3] - face[1]) * v] });
    }
    for k in 1..n - 1 {
        m.indices.extend_from_slice(&[top, top + k, top + k + 1]);
    }
    let under = m.vertices.len() as u32;
    for p in &out {
        let (u, v) = ((x - p[0]) / w, (y - p[1]) / d);
        m.vertices.push(Vertex { pos: [p[0], p[1], 0.0], normal: [0.0, 0.0, -1.0], uv: [back[0] + (back[2] - back[0]) * u, back[1] + (back[3] - back[1]) * v] });
    }
    for k in 1..n - 1 {
        m.indices.extend_from_slice(&[under, under + k + 1, under + k]);
    }
    for k in 0..out.len() {
        let (a, b) = (out[k], out[(k + 1) % out.len()]);
        quad(&mut m, [[a[0], a[1], 0.0], [b[0], b[1], 0.0], [b[0], b[1], t], [a[0], a[1], t]], [edge; 4]);
    }
    m
}
