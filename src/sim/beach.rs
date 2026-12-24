//! A beach: sand sloping up out of the sea, waves coming in, seen from the beach at four
//! times of day, with the sea worked out either of two ways, to show how they differ:
//!
//! - **Swell**: the open sea as most games draw it, waves of several lengths and directions
//!   added up, each travelling at deep water's speed for its length. Quick and lively, but it
//!   doesn't know the beach is there: the waves don't slow, steepen or break, and at the edge
//!   of the sand the water only rises and falls.
//! - **Surf**: the shallow-water equations (`math::shallow`) over the beach's own floor, a
//!   strip at a time across the shore: waves slow as the water shallows, crowd together and
//!   steepen until they break into foam (now and then throwing spray), run up the sand and
//!   drain back, leaving it wet and darker. Where a sandbar lies offshore they break on it
//!   first. (Not the tank's drops: a beach's worth of sea as drops would be millions.)
//!
//! The water is drawn by following the light at every point (as the pond's is): the sky
//! mirrored at the angle the eye meets it (Schlick's Fresnel), clouds and all, the sun's
//! glitter off the small ripples, and through the surface (Snell's law) the sand below, lit
//! in a moving net of brighter lines where the ripples overhead gather the sunlight like
//! lenses, the sea taking the red out of the light the further it goes (Beer and Lambert):
//! turquoise over sand in the shallows, deep blue further out. The sky has a layer of clouds
//! drifting on the wind, lit by the sun from the side it's on (gold at sunset, grey where
//! they're thick); the sand has its grains, a few darker and a few bits of shell, patches a
//! little paler or pinker, ripples the wind has made where it's dry, and where the sea has
//! just left it a wet shine with the sky in it. Far off, everything fades into the haze of
//! the air towards the horizon's colour. The light is morning's, noon's, sunset's or the
//! moon's.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::view;
use super::Scene;
use crate::g3d::math::{self, V3};
use crate::g3d::mesh::{Mesh, Vertex};
use crate::g3d::stage::{Batch, Look, Stage};
use crate::g3d::{Cull, Pipeline, Shader, Varyings, V4};
use crate::math::geom::Mat4;
use crate::math::par::{self, Shared};
use crate::math::seq::{hash, unit};
use crate::math::shallow::{Channel, Spray};

/// The part of the shore worked out: from the open sea (x = 0) up the beach (metres), and
/// along the shore (it repeats beyond).
const LX: f32 = 60.0;
const W: f32 = 40.0;
const NX: usize = 160;
const NY: usize = 40;
/// Where the sand meets the sea at rest, and how steeply it rises (1 in 15).
const SHORE: f32 = 42.0;
const SLOPE: f32 = 1.0 / 15.0;
const G: f32 = 9.81;
/// How far the sea goes on out to the horizon.
const FAR: f32 = 2400.0;

/// How steeply the beach rises above the water's edge (its face: steeper, as real beaches'
/// are, where the swash has piled the sand).
const FACE: f32 = 1.0 / 9.0;

/// The beach's floor at (x, y): a gentle slope under the sea, steeper above the water's edge
/// (the two eased into each other), with a sandbar offshore that's higher in some places
/// than others.
fn bed(x: f32, y: f32) -> f32 {
    let bar = 0.5 * real::expf(-((x - 27.0) / 3.5) * ((x - 27.0) / 3.5)) * (0.55 + 0.45 * real::sinf(core::f32::consts::TAU * y / W));
    let d = x - SHORE;
    // (Over 4 m either side of the edge, from one slope to the other.)
    let t = ((d + 4.0) / 8.0).clamp(0.0, 1.0);
    let ease = t * t * (3.0 - 2.0 * t);
    let face = if d > -4.0 { (FACE - SLOPE) * ease * (d + 4.0) * 0.5 + if d > 4.0 { (FACE - SLOPE) * (d - 4.0) * 0.5 } else { 0.0 } } else { 0.0 };
    d * SLOPE + face + bar
}

/// The waves coming in from the open sea (each its height, period and how many times its
/// crests lean across the stretch of shore).
const SURF: [(f32, f32, f32); 3] = [(0.30, 8.0, 1.0), (0.16, 7.1, -1.0), (0.05, 5.0, 2.0)];
/// The swell: height, period, how many times across the stretch, and a start.
const SWELL: [(f32, f32, f32, f32); 6] = [(0.34, 8.0, 1.0, 0.0), (0.18, 6.2, -1.0, 1.3), (0.10, 4.6, 2.0, 2.1), (0.05, 3.3, -3.0, 0.7), (0.025, 2.2, 5.0, 4.0), (0.012, 1.5, -7.0, 2.6)];

#[derive(Clone, Copy, PartialEq)]
enum Water {
    Surf,
    Swell,
}

/// A time of day's light: towards the sun (or the moon), its colour, the sky straight up and
/// at the horizon, the light from all round, and the deep sea's own colour.
#[derive(Clone, Copy)]
struct Light {
    name: &'static str,
    sun: V3,
    sun_col: V3,
    top: V3,
    horizon: V3,
    round: V3,
    deep: V3,
    /// The sun's disc and glow (a moon's are smaller and cooler), and stars.
    disc: f32,
    stars: bool,
    /// How much of the sky the clouds cover (0 to 1), how brightly the sun or moon lights
    /// them, and how far one sees through the air before it's half haze (metres).
    clouds: f32,
    cloud_light: f32,
    haze: f32,
}

/// From elevation and bearing (degrees; bearing 0 is straight out to sea, positive to the
/// left).
fn towards(elev: f32, bearing: f32) -> V3 {
    let (e, b) = (elev.to_radians(), bearing.to_radians());
    [-real::cosf(e) * real::cosf(b), -real::cosf(e) * real::sinf(b), real::sinf(e)]
}

fn lights() -> [Light; 4] {
    [
        Light { name: "Light: morning", sun: towards(14.0, 70.0), sun_col: [1.25, 1.05, 0.82], top: [0.36, 0.55, 0.82], horizon: [0.93, 0.86, 0.74], round: [0.42, 0.46, 0.55], deep: [0.02, 0.10, 0.16], disc: 1.0, stars: false, clouds: 0.30, cloud_light: 0.95, haze: 3500.0 },
        Light { name: "Light: noon", sun: towards(68.0, 25.0), sun_col: [1.35, 1.32, 1.24], top: [0.20, 0.42, 0.80], horizon: [0.76, 0.86, 0.95], round: [0.48, 0.56, 0.68], deep: [0.01, 0.12, 0.20], disc: 1.0, stars: false, clouds: 0.24, cloud_light: 0.80, haze: 6000.0 },
        Light { name: "Light: sunset", sun: towards(3.5, -8.0), sun_col: [1.45, 0.72, 0.36], top: [0.20, 0.22, 0.42], horizon: [1.05, 0.58, 0.34], round: [0.45, 0.38, 0.44], deep: [0.03, 0.06, 0.12], disc: 1.0, stars: false, clouds: 0.42, cloud_light: 1.0, haze: 4500.0 },
        Light { name: "Light: night", sun: towards(11.0, 6.0), sun_col: [0.36, 0.42, 0.52], top: [0.012, 0.020, 0.050], horizon: [0.050, 0.080, 0.135], round: [0.05, 0.07, 0.11], deep: [0.004, 0.012, 0.022], disc: 0.45, stars: true, clouds: 0.26, cloud_light: 0.55, haze: 3000.0 },
    ]
}

/// The sky's colour looking along `r` (one long): the horizon's colour low down, the top's
/// overhead, and round the sun its glow.
fn sky(l: &Light, r: V3) -> V3 {
    let up = r[2].max(0.0);
    let k = real::sqrtf(up);
    let near = math::dot(r, l.sun).max(0.0);
    // (A wide, faint glow round the sun and a tighter, brighter one: without the tight
    // one the whole sky went the sun's colour at sunset.)
    let (mut g2, mut g16) = (near * near, near);
    for _ in 0..4 {
        g16 *= g16;
    }
    g2 *= g2;
    core::array::from_fn(|c| {
        let base = l.horizon[c] + (l.top[c] - l.horizon[c]) * k;
        base + l.sun_col[c] * (0.12 * g2 + 0.45 * g16) * l.disc
    })
}

/// 2 to the `x`, to a part in 10,000 (plenty for light fading through air and water;
/// `real`'s is right to the last bit, and a good deal slower than a pixel can afford): the
/// whole part straight into the exponent, the rest by a cubic fitted to 2^f between 0 and 1.
#[inline(always)]
fn exp2(x: f32) -> f32 {
    let x = x.clamp(-126.0, 126.0);
    let mut i = x as i32;
    if (i as f32) > x {
        i -= 1;
    }
    let f = x - i as f32;
    let p = 1.0 + f * (0.695_424_4 + f * (0.226_307_7 + f * 0.078_268));
    f32::from_bits(((i + 127) as u32) << 23) * p
}

/// `c`, seen `dist` metres off along `d`: through that much air, part of it hidden by the
/// haze, which has the colour of the sky at the horizon that way (golden towards a low sun).
fn hazed(l: &Light, c: V3, d: V3, dist: f32) -> V3 {
    // (Nearer than 25 m it's less than a part in a hundred: left out.)
    if dist < 25.0 {
        return c;
    }
    let k = 1.0 - exp2(-dist / l.haze);
    let h = sky(l, [d[0], d[1], 0.0]);
    core::array::from_fn(|i| c[i] + (h[i] - c[i]) * k)
}

/// A square of noise that repeats, `T` points a side, from 0 to 1 and read between its
/// points smoothly: two are made with the scene (the clouds and the sand are drawn from them,
/// so a pixel looks up a few numbers instead of working the noise out).
struct Tile {
    v: Vec<f32>,
}

const T: usize = 256;

impl Tile {
    /// Smooth noise at several sizes added up (`cells`: how many across the square each size
    /// has, the largest first, each half as strong as the one before).
    fn new(seed: u32, cells: &[usize]) -> Tile {
        let mut v = vec![0.0f32; T * T];
        let (mut weight, mut total) = (1.0f32, 0.0f32);
        for (o, &p) in cells.iter().enumerate() {
            let s = seed.wrapping_add(o as u32 * 0x9e37);
            let at = |i: usize, j: usize| unit(hash(s ^ hash((i % p) as u32 ^ hash((j % p) as u32 ^ 0x2545_f491))));
            let per = p as f32 / T as f32;
            for y in 0..T {
                let fy = y as f32 * per;
                let (iy, ty) = (fy as usize, fy - real::floorf(fy));
                let sy = ty * ty * (3.0 - 2.0 * ty);
                for x in 0..T {
                    let fx = x as f32 * per;
                    let (ix, tx) = (fx as usize, fx - real::floorf(fx));
                    let sx = tx * tx * (3.0 - 2.0 * tx);
                    let top = at(ix, iy) + (at(ix + 1, iy) - at(ix, iy)) * sx;
                    let low = at(ix, iy + 1) + (at(ix + 1, iy + 1) - at(ix, iy + 1)) * sx;
                    v[y * T + x] += (top + (low - top) * sy) * weight;
                }
            }
            total += weight;
            weight *= 0.5;
        }
        // (Spread evenly from 0 to 1, each value replaced by its place among them all: then
        // clouds wherever it's over 0.7 cover 30% of the sky, whatever the noise was like.)
        let _ = total;
        let mut sorted = v.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        for x in &mut v {
            *x = sorted.partition_point(|&y| y < *x) as f32 / (T * T) as f32;
        }
        Tile { v }
    }

    /// At (u, v), the square being 1 across (and repeating).
    #[inline(always)]
    fn at(&self, u: f32, v: f32) -> f32 {
        let (x, y) = (u * T as f32, v * T as f32);
        let (mut ix, mut iy) = (x as i32, y as i32);
        ix -= ((ix as f32) > x) as i32;
        iy -= ((iy as f32) > y) as i32;
        let (tx, ty) = (x - ix as f32, y - iy as f32);
        let m = T - 1;
        let (x0, y0) = (ix as usize & m, iy as usize & m);
        let (x1, y1) = ((x0 + 1) & m, (y0 + 1) & m);
        let (a, b, c, d) = (self.v[y0 * T + x0], self.v[y0 * T + x1], self.v[y1 * T + x0], self.v[y1 * T + x1]);
        let top = a + (b - a) * tx;
        let low = c + (d - c) * tx;
        top + (low - top) * ty
    }
}

/// The scene's two squares of noise: soft shapes (from a quarter of the square down to a
/// 64th: the clouds, the sand's patches) and grain (a different value at every point).
struct Tiles {
    soft: Tile,
    grain: Tile,
}

impl Tiles {
    fn new() -> Tiles {
        Tiles { soft: Tile::new(71, &[4, 8, 16, 32, 64]), grain: Tile::new(5, &[256]) }
    }
}

/// The clouds: a layer this high (metres), drifting with the wind (metres a second), drawn
/// from the soft square laid over the sky this wide.
const CLOUD_UP: f32 = 1500.0;
const WIND: [f32; 2] = [4.0, 1.5];
const CLOUD_SQUARE: f32 = 9000.0;

/// Looking along `r` (one long) from `eye`: the cloud there, its colour and how much of the
/// sky behind it hides (0 to 1). `fine`: with their smaller shapes too (the sky's own; the
/// sea and the wet sand mirror them without).
fn cloud(l: &Light, t: &Tiles, eye: V3, r: V3, time: f32, fine: bool, behind: V3) -> (V3, f32) {
    if r[2] < 0.012 || l.clouds <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let dist = CLOUD_UP / r[2];
    let (u, v) = ((eye[0] + r[0] * dist + time * WIND[0]) / CLOUD_SQUARE, (eye[1] + r[1] * dist + time * WIND[1]) / CLOUD_SQUARE);
    // (Low down they're far off: their smaller shapes are left out there, as one pixel holds
    // many of them.)
    let small = if fine { ((r[2] - 0.012) * 7.0).min(1.0) } else { 0.0 };
    let big = t.soft.at(u, v);
    let n = if small > 0.0 { big + (t.soft.at(u * 3.7 + 0.21, v * 3.7 + 0.63) - 0.5) * 0.28 * small } else { big };
    let edge = 1.0 - l.clouds;
    let cover = ((n - edge) / 0.09).clamp(0.0, 1.0);
    if cover <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    // Lit: greyer where it's thick (the light has further to come through it), and where
    // more of it lies towards the sun, in its own shade; the thin edges near the sun shine.
    let thick = ((n - edge) / 0.3).clamp(0.0, 1.0);
    // (Mirrored, they're seen through the ripples: their own shade is left out there.)
    let high = l.sun[2].max(0.0);
    let towards = if fine {
        let flat = real::sqrtf(l.sun[0] * l.sun[0] + l.sun[1] * l.sun[1]).max(1e-3);
        (t.soft.at(u + l.sun[0] / flat * 0.035, v + l.sun[1] / flat * 0.035) - big).max(0.0)
    } else {
        0.0
    };
    let shade = (thick * (0.30 + 0.35 * high) + towards * 3.5 * (1.0 - high)).min(0.85);
    let mut g = math::dot(r, l.sun).max(0.0);
    for _ in 0..4 {
        g *= g;
    }
    let col: V3 = core::array::from_fn(|c| {
        let bright = l.sun_col[c] * 0.78 * l.cloud_light + l.top[c] * 0.30;
        let dark = l.round[c] * 0.92 + l.horizon[c] * 0.14;
        bright + (dark - bright) * shade + l.sun_col[c] * g * (1.0 - thick) * 1.1 * l.disc
    });
    // (Far off, the air between hides them in the sky's colour there, `behind`.)
    let far = 1.0 - exp2(-dist / 26_000.0);
    (core::array::from_fn(|c| col[c] + (behind[c] - col[c]) * far), cover)
}

/// The sky that way, clouds and all (`r` one long).
fn sky_seen(l: &Light, t: &Tiles, eye: V3, r: V3, time: f32, fine: bool) -> V3 {
    let mut c = sky(l, [r[0], r[1], r[2].max(0.0)]);
    let (cc, a) = cloud(l, t, eye, r, time, fine, c);
    if a > 0.0 {
        for k in 0..3 {
            c[k] += (cc[k] - c[k]) * a;
        }
    }
    c
}

/// How the ground is lit, for each part of its own colour: by the sun (times how squarely
/// it faces it), and by the sky all round (warmer where the sun has coloured the sky low
/// down); brought to the brightness the eye settles to at that time of day, so the sand
/// isn't dim in the morning's low sun.
#[derive(Clone, Copy)]
struct Lit {
    sun: V3,
    sky: V3,
}

impl Lit {
    fn new(l: &Light) -> Lit {
        let round: V3 = core::array::from_fn(|c| l.round[c] * 0.7 + l.horizon[c] * 0.3);
        let flat: V3 = core::array::from_fn(|c| l.sun_col[c] * 0.65 * l.sun[2].max(0.0) + round[c] * 0.45);
        // (A low sun in front leaves the sand darker than the sky, as it is.)
        let low = 0.55 + 0.45 * (l.sun[2] * 4.0).clamp(0.0, 1.0);
        let want = (0..3).map(|c| l.sun_col[c] * 0.55 + l.round[c]).fold(0.0f32, f32::max).min(1.0) * 0.9 * low;
        let e = want / flat.iter().fold(1e-3f32, |a, &b| a.max(b));
        Lit { sun: core::array::from_fn(|c| l.sun_col[c] * 0.65 * e), sky: core::array::from_fn(|c| round[c] * 0.45 * e) }
    }

    /// The light on a surface facing `n`, the sun's part times `sun` (1, or what the ripples
    /// overhead gather there).
    #[inline]
    fn on(&self, l: &Light, n: V3, sun: f32) -> V3 {
        let s = math::dot(n, l.sun).max(0.0) * sun;
        let k = 0.75 + 0.25 * n[2];
        core::array::from_fn(|c| self.sun[c] * s + self.sky[c] * k)
    }
}

/// How much of something `size` across is drawn where a pixel reaches `fp` metres: all of
/// it while the pixel is a quarter of its size or less, none once they're the same (it
/// would only glitter).
#[inline]
fn shown(fp: f32, size: f32) -> f32 {
    (1.0 - (fp - size * 0.25) / (size * 0.75)).clamp(0.0, 1.0)
}

/// The sand at (x, y): its colour (how much of each colour it gives back) and its slope
/// there from the wind's ripples (along x and y). `fp`: how far a pixel reaches there
/// (metres), `wet` 0 dry to 1 soaked.
fn sand(t: &Tiles, x: f32, y: f32, fp: f32, wet: f32) -> (V3, [f32; 2]) {
    // Patches from 10 m across down to half a metre, a little paler or darker, pinker or
    // greyer.
    let big = t.soft.at(x * (1.0 / 41.0), y * (1.0 / 41.0)) - 0.5;
    let b = big * 0.17;
    let mut c = [0.80 + b + big * 0.02, 0.69 + b, 0.51 + b * 0.8 - big * 0.05];
    // Its grains near by: a speckle, now and then a dark grain or a pale bit of shell.
    let near = shown(fp, 0.05);
    if near > 0.0 {
        let g = t.grain.at(x * (1.0 / 2.6), y * (1.0 / 2.6));
        let s = (g - 0.5) * 0.20 * near;
        let speck = if g > 0.972 {
            -(g - 0.972) * 16.0
        } else if g < 0.01 {
            (0.01 - g) * 30.0
        } else {
            0.0
        } * near;
        for k in 0..3 {
            c[k] = (c[k] * (1.0 + s + speck)).max(0.05);
        }
    }
    // Coarser grain, further off.
    let mid_near = shown(fp, 0.25);
    if mid_near > 0.0 {
        let g = t.grain.at(x * (1.0 / 12.0) + 0.5, y * (1.0 / 12.0) + 0.5) - 0.5;
        for k in 0..3 {
            c[k] *= 1.0 + g * 0.10 * mid_near;
        }
    }
    // Ripples the wind has made, where it's dry: about 13 cm apart, gently curving, their
    // steeper side away from the sea.
    let mut slope = [0.0, 0.0];
    let rip = shown(fp, 0.07) * (1.0 - wet);
    if rip > 0.0 {
        let bend = big * 0.9;
        let (s, co) = crate::math::trig::sincos((x * 0.96 + y * 0.28 + bend) * (core::f32::consts::TAU / 0.13));
        let d = (co + 0.4 * (co * co - s * s)) * 0.10 * rip;
        slope = [d * 0.96, d * 0.28];
    }
    // Wet: darker (the water between the grains lets less light back out), a little cooler.
    if wet > 0.0 {
        let k = wet * 0.45;
        c = [c[0] * (1.0 - k), c[1] * (1.0 - k * 0.95), c[2] * (1.0 - k * 0.85)];
    }
    (c, slope)
}

/// How much the ripples on the water gather the sun's light onto the floor at (x, y) (1 on
/// average). Each ripple is a little lens: the light through a point of the surface lands
/// where the slope there sends it, so a patch of floor is as bright as the patch of surface
/// whose light lands on it is big: one over how much the landing squeezes it (the Jacobian
/// of where the light lands). Where that comes near nothing the light is focused into the
/// bright lines of the net.
fn caustic(x: f32, y: f32, time: f32) -> f32 {
    // (Seven ripples about a metre long from all round; each the same curvature, so none
    // leads. The landing squeeze: 1 plus how far the light goes, times the surface's
    // curvature.)
    const R: [(f32, f32, f32, f32); 7] = [(0.99, -0.16, 6.4, 2.7), (0.89, 0.46, 5.6, 2.15), (0.63, 0.78, 6.0, 2.6), (0.37, 0.93, 7.35, 2.28), (-0.2, 0.98, 8.5, 2.61), (-0.76, 0.66, 6.7, 2.47), (-0.93, 0.36, 6.8, 1.5)];
    const FOCUS: f32 = 0.9;
    let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
    for &(a, b, k, s) in &R {
        let w = sin((a * x + b * y) * k + time * s);
        xx -= a * a * w;
        yy -= b * b * w;
        xy -= a * b * w;
    }
    let j = (1.0 + FOCUS * xx) * (1.0 + FOCUS * yy) - FOCUS * FOCUS * xy * xy;
    (1.0 / (j.abs() + 0.06)).min(5.0) * (1.0 / 1.64)
}

pub struct BeachScene {
    water: Water,
    light: usize,
    /// Surf: a strip of sea across the shore at each place along it, its spray, and over the
    /// whole beach how much foam lies on the water and how wet the sand is (0 to 1).
    rows: Vec<Channel>,
    spray: Vec<Spray>,
    foam: Vec<f32>,
    wet: Vec<f32>,
    time: f32,
    steps: usize,
    view: (usize, usize),
    /// Which way the viewer looks (radians from straight out to sea; dragging turns it).
    yaw: f32,
    stage: Stage,
    /// The noise the clouds and the sand are drawn from.
    tiles: Tiles,
    /// The sand and the dunes behind (they don't change: made once).
    ground: Mesh,
    ball: Mesh,
}

impl BeachScene {
    pub fn new(w: usize, h: usize) -> BeachScene {
        let dx = LX / NX as f32;
        let rows: Vec<Channel> = (0..NY)
            .map(|j| {
                let y = (j as f32 + 0.5) * W / NY as f32;
                let mut c = Channel::new(NX, LX);
                for i in 0..NX {
                    c.bed[i] = bed((i as f32 + 0.5) * dx, y);
                }
                c.fill_to(0.0);
                c.rough = 0.02;
                c
            })
            .collect();
        let mut b = BeachScene {
            water: Water::Surf,
            light: 0,
            rows,
            spray: (0..NY).map(|j| Spray::new(0.004, 60, 1 + j as u64)).collect(),
            foam: vec![0.0; NX * NY],
            wet: vec![0.0; NX * NY],
            time: 0.0,
            steps: 0,
            view: (w, h),
            yaw: 0.25,
            stage: Stage::new().halving(),
            tiles: Tiles::new(),
            ground: Self::ground(),
            ball: Mesh::sphere(3, 6),
        };
        // (The waves already in, as if it had been going a while.)
        for _ in 0..30 * 14 {
            b.surf(1.0 / 30.0);
        }
        b
    }

    /// The incoming wave's height at the open sea's edge, `y` along the shore, at time `t`.
    fn incoming(t: f32, y: f32) -> f32 {
        SURF.iter().map(|&(a, period, m)| a * real::cosf(core::f32::consts::TAU * (t / period - m * y / W))).sum()
    }

    /// The swell's height at (x, y) at time `t` (deep water: each wave's speed g/ω).
    fn swell(t: f32, x: f32, y: f32) -> f32 {
        SWELL
            .iter()
            .map(|&(a, period, m, start)| {
                let w = core::f32::consts::TAU / period;
                let k = w * w / G;
                let ky = (core::f32::consts::TAU * m / W).clamp(-0.9 * k, 0.9 * k);
                let kx = real::sqrtf(k * k - ky * ky);
                a * real::cosf(kx * x + ky * y - w * t + start)
            })
            .sum()
    }

    /// Surf: every strip of sea a step on (on every core), its spray, the foam and the wet sand.
    fn surf(&mut self, dt: f32) {
        self.time += dt;
        let t = self.time;
        let d0 = -bed(0.0, 0.0);
        let rows = Shared(self.rows.as_mut_ptr());
        let sprays = Shared(self.spray.as_mut_ptr());
        let steps = core::sync::atomic::AtomicUsize::new(0);
        par::run(NY, &|j| {
            let (rows, sprays) = (&rows, &sprays);
            // SAFETY: each part has its own strip and its own spray.
            let (c, s) = unsafe { (&mut *rows.0.add(j), &mut *sprays.0.add(j)) };
            let y = (j as f32 + 0.5) * W / NY as f32;
            let eta = Self::incoming(t, y);
            c.sea = Some((d0 + eta, eta * real::sqrtf(G / d0)));
            steps.fetch_add(c.step(dt), core::sync::atomic::Ordering::Relaxed);
            s.throw(c, dt);
            s.step(c, dt);
        });
        self.steps = steps.into_inner() / NY;
        self.across(dt);
        // Foam: made where a front breaks (steep and fast) and where the swash runs thin and
        // quick up the sand; carried along with the water, fading over a few seconds.
        let dx = LX / NX as f32;
        for j in 0..NY {
            let c = &self.rows[j];
            let row = &mut self.foam[j * NX..(j + 1) * NX];
            let old: Vec<f32> = row.to_vec();
            for i in 0..NX {
                let u = c.speed(i);
                let from = (i as f32 - u * dt / dx).clamp(0.0, NX as f32 - 1.001);
                let (k, f) = (from as usize, from - real::floorf(from));
                let carried = old[k] + (old[k + 1] - old[k]) * f;
                let (l, r) = (i.saturating_sub(1), (i + 1).min(NX - 1));
                let steep = ((c.h[r] + c.bed[r]) - (c.h[l] + c.bed[l])).abs() / (2.0 * dx) - SLOPE;
                let made = if c.h[i] > 0.02 { (steep - 0.12).max(0.0) * 4.0 * (u.abs() - 0.6).max(0.0) } else { 0.0 } + if c.h[i] > 0.004 && c.h[i] < 0.25 { (u.abs() - 1.2).max(0.0) * 0.25 } else { 0.0 };
                row[i] = if c.h[i] > 0.002 { (carried * (1.0 - 0.7 * dt) + made * dt * 6.0).min(1.0) } else { 0.0 };
                let wet = &mut self.wet[j * NX + i];
                *wet = if c.h[i] > 0.004 { 1.0 } else { *wet * (1.0 - 0.06 * dt) };
            }
        }
    }

    /// Water passing between neighbouring strips: from the higher surface to the lower, a
    /// share of the difference each step, carrying its flow with it. (The strips are worked
    /// out one by one across the shore; without this, each ran up the sand by itself, and the
    /// water's edge was a staircase. Still water, level, passes none; none comes from dry sand.)
    fn across(&mut self, dt: f32) {
        // (About as fast as a wave crosses a strip: √(g h) over its width.)
        let k = (6.0 * dt).min(0.2);
        let mut moved = vec![(0.0f32, 0.0f32); NX * NY];
        for j in 0..NY {
            let (a, b) = (&self.rows[j], &self.rows[(j + 1) % NY]);
            for i in 0..NX {
                let f = k * 0.5 * ((a.bed[i] + a.h[i]) - (b.bed[i] + b.h[i]));
                // (Never more than a quarter of what's there: two neighbours can't take it all.)
                let f = f.clamp(-0.25 * b.h[i], 0.25 * a.h[i]);
                if f == 0.0 {
                    continue;
                }
                let (from, at) = if f > 0.0 { (a, i) } else { (b, i) };
                let q = f * from.q[at] / from.h[at];
                let (ja, jb) = (j * NX + i, (j + 1) % NY * NX + i);
                moved[ja].0 -= f;
                moved[ja].1 -= q;
                moved[jb].0 += f;
                moved[jb].1 += q;
            }
        }
        for j in 0..NY {
            let c = &mut self.rows[j];
            for i in 0..NX {
                let (dh, dq) = moved[j * NX + i];
                c.h[i] = (c.h[i] + dh).max(0.0);
                c.q[i] += dq;
            }
        }
    }

    /// The water's top, depth and foam at strip `j`, column `i` (the floor less a little
    /// where it's dry, so the sand hides it).
    fn at(&self, i: usize, j: usize) -> (f32, f32, f32) {
        let dx = LX / NX as f32;
        let (x, y) = ((i as f32 + 0.5) * dx, (j as f32 + 0.5) * W / NY as f32);
        match self.water {
            Water::Surf => {
                let c = &self.rows[j];
                let h = c.h[i];
                if h > 0.003 {
                    (c.bed[i] + h, h, self.foam[j * NX + i])
                } else {
                    (c.bed[i] - 0.06, 0.0, 0.0)
                }
            }
            Water::Swell => {
                let b = bed(x, y);
                let top = Self::swell(self.time, x, y);
                if top > b + 0.003 { (top, top - b, 0.0) } else { (b - 0.06, 0.0, 0.0) }
            }
        }
    }

    /// The sand: the worked-out stretch, repeated along the shore out to the horizon either
    /// side (`rows_along`), and the dunes behind.
    fn ground() -> Mesh {
        let dx = LX / NX as f32;
        let mut sand = Mesh::default();
        let cols = NX + 24;
        let xs: Vec<f32> = (0..cols).map(|i| if i < NX { (i as f32 + 0.5) * dx } else { LX + (i - NX + 1) as f32 * 1.8 }).collect();
        let rows = rows_along();
        for &(y, _) in &rows {
            for (i, &x) in xs.iter().enumerate() {
                let mut z = bed(x, y);
                if i >= NX {
                    // (Dunes: the slope easing off, in low humps.)
                    z = bed(LX, y) + (x - LX) * 0.03 + 0.6 * view::layered(x * 0.06, y * 0.05, 5, 3) - 0.3;
                }
                sand.vertices.push(Vertex { pos: [x, y, z], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
            }
        }
        for j in 0..rows.len() as u32 - 1 {
            for i in 0..cols as u32 - 1 {
                let a = j * cols as u32 + i;
                let b = a + cols as u32;
                sand.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
            }
        }
        smooth_normals(&mut sand);
        sand
    }
}

/// How wet the sand is at (x, y), 0 to 1: as the surf left it (`wet`), or for the swell
/// (which rises and falls at the edge), wet as far up as it reaches.
fn wet_at(wet: &[f32], surf: bool, x: f32, y: f32) -> f32 {
    if !surf {
        return ((0.75 - bed(x, y)) / 0.3).clamp(0.0, 0.7);
    }
    if x >= LX {
        return 0.0;
    }
    let (dx, dy) = (LX / NX as f32, W / NY as f32);
    let fx = (x / dx - 0.5).clamp(0.0, NX as f32 - 1.001);
    let (v, n) = (y / dy - 0.5, NY as f32);
    let fy = v - real::floorf(v / n) * n;
    let (i, j) = (fx as usize, (fy as usize).min(NY - 1));
    let (tx, ty) = (fx - i as f32, fy - j as f32);
    let j1 = (j + 1) % NY;
    let top = wet[j * NX + i] + (wet[j * NX + i + 1] - wet[j * NX + i]) * tx;
    let low = wet[j1 * NX + i] + (wet[j1 * NX + i + 1] - wet[j1 * NX + i]) * tx;
    top + (low - top) * ty
}

/// Where the rows of the sea and the sand lie along the shore, each with the strip of the
/// worked-out stretch it shows: every strip three times over (the viewer in the middle
/// one), then on either side rows further and further apart out to the horizon. (With only
/// the three, the sea was 120 m wide, and its far end rose into a hill against the sky.)
fn rows_along() -> Vec<(f32, usize)> {
    let dy = W / NY as f32;
    let strip = |y: f32| (real::floorf(y / dy) as i32).rem_euclid(NY as i32) as usize;
    let mut mid: Vec<(f32, usize)> = (0..=3 * NY).map(|jj| ((jj as f32 + 0.5) * dy - W, jj % NY)).collect();
    let (lo, hi) = (mid[0].0, mid[mid.len() - 1].0);
    let mut side = Vec::new();
    let (mut step, mut off) = (dy, 0.0f32);
    while off < FAR * 1.2 {
        step *= 1.4;
        off += step;
        side.push(off);
    }
    let mut rows: Vec<(f32, usize)> = side.iter().rev().map(|&o| (lo - o, strip(lo - o))).collect();
    rows.append(&mut mid);
    rows.extend(side.iter().map(|&o| (hi + o, strip(hi + o))));
    rows
}

/// The sky: a dome round the viewer, its colour worked out at every pixel (the clouds are
/// too fine for its corners to carry them).
struct SkyDome<'a> {
    mvp: Mat4,
    eye: V3,
    light: Light,
    tiles: &'a Tiles,
    time: f32,
}

impl Shader for SkyDome<'_> {
    type Vertex = Vertex;
    const VARYINGS: usize = 1;

    fn vertex(&self, v: &Vertex, out: &mut Varyings) -> V4 {
        out[0] = [v.pos[0], v.pos[1], v.pos[2], 1.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, _front: bool) -> Option<V4> {
        let r = math::normalize(math::sub([var[0][0], var[0][1], var[0][2]], self.eye));
        let c = sky_seen(&self.light, self.tiles, self.eye, r, self.time, true);
        Some([c[0], c[1], c[2], 1.0])
    }
}

/// The sand, lit at every pixel: its grains and ripples near by, darker and shining where
/// the sea has just left it.
struct SandLook<'a> {
    mvp: Mat4,
    eye: V3,
    light: Light,
    lit: Lit,
    tiles: &'a Tiles,
    wet: &'a [f32],
    surf: bool,
    time: f32,
}

impl SandLook<'_> {
    fn shade(&self, var: &Varyings, fp: f32) -> Option<V4> {
        let l = &self.light;
        let p = [var[0][0], var[0][1], var[0][2]];
        let n0 = [var[1][0], var[1][1], var[1][2]];
        let wet = wet_at(self.wet, self.surf, p[0], p[1]);
        let (albedo, slope) = sand(self.tiles, p[0], p[1], fp, wet);
        let n = math::normalize([n0[0] - slope[0], n0[1] - slope[1], n0[2]]);
        let on = self.lit.on(l, n, 1.0);
        let mut out: V3 = core::array::from_fn(|c| albedo[c] * on[c]);
        let d = math::normalize(math::sub(p, self.eye));
        let dist = math::length(math::sub(p, self.eye));
        // Just left by the sea, a film of water on it: the sky mirrored, and the sun.
        let film = ((wet - 0.72) / 0.28).clamp(0.0, 1.0);
        if film > 0.0 {
            let n = math::normalize(n0);
            let cos_i = (-math::dot(d, n)).clamp(0.0, 1.0);
            let r = math::sub(d, math::scale(n, -2.0 * cos_i));
            let mirrored = sky_seen(l, self.tiles, self.eye, [r[0], r[1], r[2].abs()], self.time, false);
            let m = 1.0 - cos_i;
            let fres = (F0 + (1.0 - F0) * m * m * m * m * m) * film * 0.85;
            let mut g = math::dot(r, l.sun).max(0.0);
            for _ in 0..7 {
                g *= g;
            }
            for c in 0..3 {
                out[c] += (mirrored[c] - out[c]) * fres + l.sun_col[c] * g * 2.0 * film * l.disc;
            }
        }
        let out = hazed(l, out, d, dist);
        Some([out[0], out[1], out[2], 1.0])
    }
}

impl Shader for SandLook<'_> {
    type Vertex = Vertex;
    const VARYINGS: usize = 2;
    const DERIVATIVES: bool = true;

    fn vertex(&self, v: &Vertex, out: &mut Varyings) -> V4 {
        out[0] = [v.pos[0], v.pos[1], v.pos[2], 1.0];
        out[1] = [v.normal[0], v.normal[1], v.normal[2], 0.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, _front: bool) -> Option<V4> {
        self.shade(var, 0.05)
    }

    fn fragment_d(&self, var: &Varyings, dx: &Varyings, dy: &Varyings, _front: bool) -> Option<V4> {
        let along = |d: &Varyings| d[0][0] * d[0][0] + d[0][1] * d[0][1] + d[0][2] * d[0][2];
        self.shade(var, real::sqrtf(along(dx).max(along(dy))))
    }
}

/// The sea's surface, drawn by following the light at every point of it. Each corner carries
/// its depth and its foam (in the picture coordinates).
struct Sea<'a> {
    mvp: Mat4,
    eye: V3,
    light: Light,
    lit: Lit,
    tiles: &'a Tiles,
    time: f32,
}

/// A sine quick enough for every pixel (the shader's patterns don't need `real`'s last bit).
#[inline]
fn sin(x: f32) -> f32 {
    crate::math::trig::sincos(x).0
}

/// How much of each of red, green and blue the sea takes a metre.
const TAKES: [f32; 3] = [0.55, 0.085, 0.04];
/// And how much of every colour it turns aside a metre (what's in it: fine sand, plankton),
/// so the floor is lost a few metres down even where the water's clear.
const CLOUDY: f32 = 0.10;
const F0: f32 = 0.02;
const WATER: f32 = 1.333;

impl Shader for Sea<'_> {
    type Vertex = Vertex;
    const VARYINGS: usize = 3;
    const DERIVATIVES: bool = true;

    fn vertex(&self, v: &Vertex, out: &mut Varyings) -> V4 {
        out[0] = [v.pos[0], v.pos[1], v.pos[2], 1.0];
        out[1] = [v.normal[0], v.normal[1], v.normal[2], 0.0];
        out[2] = [v.uv[0], v.uv[1], 0.0, 0.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, _front: bool) -> Option<V4> {
        self.shade(var, 0.05)
    }

    fn fragment_d(&self, var: &Varyings, dx: &Varyings, dy: &Varyings, _front: bool) -> Option<V4> {
        let along = |d: &Varyings| d[0][0] * d[0][0] + d[0][1] * d[0][1] + d[0][2] * d[0][2];
        self.shade(var, real::sqrtf(along(dx).max(along(dy))))
    }
}

impl Sea<'_> {
    /// The colour at a point of the sea (`fp`: how far a pixel reaches there, metres).
    fn shade(&self, var: &Varyings, fp: f32) -> Option<V4> {
        let l = &self.light;
        let p = [var[0][0], var[0][1], var[0][2]];
        let (depth, foam) = (var[2][0], var[2][1].clamp(0.0, 1.0));
        let d = math::normalize(math::sub(p, self.eye));
        let dist = math::length(math::sub(p, self.eye));
        // The small ripples on every wave (fading with distance into a rougher surface for
        // the sun to glitter off).
        // (Several short waves in directions that don't line up, so they make no pattern;
        // gone beyond a hundred metres or so, where a pixel covers many of them.)
        let t = self.time;
        let ripple = 0.045 / (1.0 + dist * 0.12);
        let (rx, ry) = if ripple > 0.004 {
            let w = |a: f32, b: f32, k: f32, s: f32| sin(p[0] * a * k + p[1] * b * k + t * s);
            (
                w(0.83, 0.56, 3.1, 2.4) + 0.7 * w(-0.31, 0.95, 4.7, 3.1) + 0.5 * w(0.97, -0.24, 6.9, 3.8) + 0.35 * w(0.42, -0.91, 9.3, 4.5),
                w(0.56, -0.83, 3.4, 2.2) + 0.7 * w(0.95, 0.31, 5.2, 2.9) + 0.5 * w(-0.24, -0.97, 7.4, 3.6) + 0.35 * w(-0.91, 0.42, 10.1, 4.9),
            )
        } else {
            (0.0, 0.0)
        };
        let n = math::normalize([var[1][0] + ripple * rx, var[1][1] + ripple * ry, var[1][2]]);
        let cos_i = (-math::dot(d, n)).clamp(0.0, 1.0);
        // Off the surface: the sky that way, and the sun's glitter (a wider glint further off,
        // where each pixel covers many ripples).
        let r = math::sub(d, math::scale(n, -2.0 * cos_i));
        // (Further off, the ripples too small to draw are still there, a pixel holding many:
        // the sea's surface leans about 0.15 either way on average in a light wind (as Cox
        // and Munk measured from the sun's glitter). Facing the eye more squarely, they mirror
        // less, and more of the bluer sky higher up: without them the far sea was a flat
        // mirror of the pale horizon.)
        let rough = 0.15 * (1.0 - ripple / 0.045);
        let cos_i = (cos_i + rough * 0.8).min(1.0);
        let up = r[2].abs() + rough * 1.2;
        let flat = real::sqrtf((r[0] * r[0] + r[1] * r[1]) / (1.0 - r[2] * r[2]).max(1e-6) * (1.0 - (up * up).min(1.0)));
        let seen = [r[0] / real::sqrtf(r[0] * r[0] + r[1] * r[1]).max(1e-6) * flat, r[1] / real::sqrtf(r[0] * r[0] + r[1] * r[1]).max(1e-6) * flat, up.min(1.0)];
        let mirrored = sky_seen(l, self.tiles, self.eye, seen, t, false);
        let near = math::dot(r, l.sun).max(0.0);
        let mut tight = near;
        for _ in 0..9 {
            tight *= tight;
        }
        let mut wide = near;
        for _ in 0..6 {
            wide *= wide;
        }
        let far = (dist / 400.0).min(1.0);
        let glitter = (tight * 6.0 * (1.0 - far) + wide * (0.4 + 1.4 * far)) * l.disc;
        // Through it: bent down to the sand, the sea taking some of each colour on the way,
        // and giving back its own deep colour from the light scattered in it.
        let scatter: V3 = core::array::from_fn(|c| l.deep[c] * (1.0 + 2.5 * (l.round[c] + 0.6 * l.sun_col[c] * l.sun[2].max(0.0))));
        // (The near sea's depth runs down to none at its edge: there, the wet sand itself.
        // The far sea, deep, shows only its own colour.)
        let depth = depth.max(0.0);
        let under: V3 = if depth < 40.0 {
            let eta = 1.0 / WATER;
            let k2 = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
            let tdir = math::add(math::scale(d, eta), math::scale(n, eta * cos_i - real::sqrtf(k2.max(0.0))));
            let path = depth / (-tdir[2]).max(0.18);
            let f = math::add(p, math::scale(tdir, path));
            // (The wet sand, lit through the ripples: the sunlight they gather into a net of
            // bright lines, sharp in the shallows, softer deeper down, and only where a pixel
            // is small enough to show them.)
            // (Under the water the sand is lighter than wet sand in the air: no film on top.)
            let (floor, _) = sand(self.tiles, f[0], f[1], fp, 0.55);
            let net = 0.75 * shown(fp, 0.15) * (depth / 0.12).min(1.0) * exp2(-depth * 0.6);
            let gather = if net > 0.0 { 1.0 + (caustic(f[0], f[1], t) - 1.0) * net } else { 1.0 };
            let on = self.lit.on(l, [0.0, 0.0, 1.0], gather);
            core::array::from_fn(|c| {
                let kept = exp2(-(TAKES[c] + CLOUDY) * core::f32::consts::LOG2_E * path);
                floor[c] * on[c] * kept + scatter[c] * (1.0 - kept)
            })
        } else {
            scatter
        };
        let m = 1.0 - cos_i;
        let m2 = m * m;
        let fres = F0 + (1.0 - F0) * m2 * m2 * m;
        let mut out: V3 = core::array::from_fn(|c| under[c] + (mirrored[c] - under[c]) * fres + l.sun_col[c] * glitter);
        // Foam: white, lit by the sun on its side and the sky all round; in lacy streaks
        // that thin out as it fades (only solid where there's most).
        if foam > 0.02 {
            let lace = 0.5 + 0.25 * (sin(p[0] * 2.3 + sin(p[1] * 1.7) * 2.2) + sin(p[1] * 3.1 + sin(p[0] * 1.3 + t * 0.4) * 2.0));
            let cover = ((foam * 1.5 - (1.0 - lace) * 0.9) * 2.0).clamp(0.0, 1.0);
            let lit = math::dot(n, l.sun).max(0.0);
            for c in 0..3 {
                let white = (0.85 * (l.round[c] * 1.1 + l.sun_col[c] * 0.6 * lit)).min(0.97);
                out[c] += (white - out[c]) * cover * 0.85;
            }
        }
        let out = hazed(l, out, d, dist);
        Some([out[0], out[1], out[2], 1.0])
    }
}

impl Scene for BeachScene {
    fn step(&mut self, dt: f32) {
        match self.water {
            Water::Surf => self.surf(dt),
            Water::Swell => self.time += dt,
        }
    }

    fn render(&mut self, out: &mut [u32], w: usize, h: usize, mark: u32) {
        self.view = (w, h);
        let l = lights()[self.light];
        let dx = LX / NX as f32;
        let dy = W / NY as f32;
        // The viewer stands on the beach, looking out to sea.
        let (yaw, bx) = (self.yaw, 58.0);
        let eye = [bx, W * 0.5, bed(bx, W * 0.5) + 1.65];
        let ahead = [-real::cosf(yaw), -real::sinf(yaw), -0.06];
        // (The water at every point first: its top, depth and foam. A dry point next to water
        // takes that water's level, so the water's surface meets the sand where the two really
        // cross, not at the nearest point: the edge is smooth.)
        let mut grid: Vec<(f32, f32, f32)> = (0..NY * NX).map(|k| self.at(k % NX, k / NX)).collect();
        let wet: Vec<bool> = grid.iter().map(|g| g.1 > 0.0).collect();
        for j in 0..NY {
            for i in 0..NX {
                if wet[j * NX + i] {
                    continue;
                }
                let mut level = f32::MIN;
                for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (ii, jj) = (i as i32 + di, (j as i32 + dj).rem_euclid(NY as i32));
                    if ii >= 0 && (ii as usize) < NX && wet[jj as usize * NX + ii as usize] {
                        level = level.max(grid[jj as usize * NX + ii as usize].0);
                    }
                }
                if level > f32::MIN {
                    grid[j * NX + i].0 = level;
                }
            }
        }
        let (water, time) = (self.water, self.time);
        let st = &mut self.stage;
        st.begin(w, h, 0);
        st.restless();
        st.camera_range(eye, math::add(eye, math::scale(ahead, 50.0)), [0.0, 0.0, 1.0], 0.78, 0.4, FAR * 1.4);
        st.light = l.sun;
        st.backdrop(0, 0);
        let tiles = &self.tiles;
        let lit = Lit::new(&l);
        // The sky: a dome round the viewer, its colour and clouds worked out at every pixel.
        {
            const AZ: usize = 24;
            let elevs = [-6.0f32, 0.0, 3.0, 8.0, 15.0, 25.0, 40.0, 60.0, 80.0, 90.0];
            let mut dome = Mesh::default();
            for &e in &elevs {
                for a in 0..=AZ {
                    let az = a as f32 / AZ as f32 * core::f32::consts::TAU;
                    let (ce, se) = (real::cosf(e.to_radians()), real::sinf(e.to_radians()));
                    let dir = [ce * real::cosf(az), ce * real::sinf(az), se];
                    dome.vertices.push(Vertex { pos: math::add(eye, math::scale(dir, FAR * 1.2)), normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
                }
            }
            for r in 0..elevs.len() as u32 - 1 {
                for a in 0..AZ as u32 {
                    let (p, q) = (r * (AZ as u32 + 1) + a, (r + 1) * (AZ as u32 + 1) + a);
                    dome.indices.extend_from_slice(&[p, p + 1, q, p + 1, q + 1, q]);
                }
            }
            let shader = SkyDome { mvp: st.view_proj(), eye, light: l, tiles, time };
            st.draw(&shader, &Pipeline { cull: Cull::None, ..Pipeline::SOLID }, &dome.vertices, Some(&dome.indices));
        }
        // The sun (or the moon), dimmed by a cloud in front, and at night the stars where
        // there's none.
        let (mut gv, mut gi) = (Vec::new(), Vec::new());
        {
            let (_, hidden) = cloud(&l, tiles, eye, l.sun, time, true, [0.0; 3]);
            let k = 1.0 - 0.9 * hidden;
            let sun_at = math::add(eye, math::scale(l.sun, FAR * 1.1));
            let s = FAR * 1.1;
            view::halo(&mut gv, &mut gi, st, sun_at, s * 0.022 * l.disc, [l.sun_col[0] * 2.2 * k, l.sun_col[1] * 2.2 * k, l.sun_col[2] * 2.2 * k]);
            view::halo(&mut gv, &mut gi, st, sun_at, s * 0.12 * l.disc, [l.sun_col[0] * 0.25 * k, l.sun_col[1] * 0.22 * k, l.sun_col[2] * 0.2 * k]);
            if l.stars {
                for n in 0..260u32 {
                    let (u, v) = (unit(hash(n * 2 + 11)), unit(hash(n * 2 + 12)));
                    let e = real::asinf(0.06 + 0.94 * v * v);
                    let az = u * core::f32::consts::TAU;
                    let dir = [real::cosf(e) * real::cosf(az), real::cosf(e) * real::sinf(az), real::sinf(e)];
                    let (_, hidden) = cloud(&l, tiles, eye, dir, time, true, [0.0; 3]);
                    let b = (0.35 + 0.9 * unit(hash(n + 999))) * (1.0 - hidden);
                    if b > 0.02 {
                        view::halo(&mut gv, &mut gi, st, math::add(eye, math::scale(dir, FAR)), FAR * 0.0028, [b * 0.9, b * 0.92, b]);
                    }
                }
            }
        }
        view::glow(st, &gv, &gi);
        let tint = |c: V3| view::rgb_f(c[0] * 255.0, c[1] * 255.0, c[2] * 255.0);
        let copies = [-1.0f32, 0.0, 1.0];
        let surf = water == Water::Surf;
        let shader = SandLook { mvp: st.view_proj(), eye, light: l, lit, tiles, wet: &self.wet, surf, time };
        st.draw(&shader, &Pipeline { cull: Cull::None, ..Pipeline::SOLID }, &self.ground.vertices, Some(&self.ground.indices));
        // The sea: out to the horizon, then the worked-out stretch, each corner its depth and
        // foam; the far sea's waves joined smoothly to the near's; and along the shore, out
        // to the horizon either side.
        let mut sea = Mesh::default();
        {
            let far_cols = 26usize;
            let far_x: Vec<f32> = (0..far_cols).map(|k| -FAR * real::powf(1.0 - k as f32 / far_cols as f32, 3.0) - 0.0001).collect();
            let edge: Vec<(f32, f32, f32)> = (0..NY).map(|j| grid[j * NX]).collect();
            let d0 = -bed(0.0, 0.0);
            let rows = rows_along();
            let cols = far_cols + NX;
            for &(y, j) in &rows {
                for k in 0..cols {
                    let (x, (z, depth, foam)) = if k < far_cols {
                        let x = far_x[k];
                        let wave = match water {
                            Water::Surf => Self::incoming(time + x / real::sqrtf(G * 2.8), y),
                            Water::Swell => Self::swell(time, x, y),
                        };
                        // (Near the edge, the far sea's wave brought to the worked-out water's.)
                        let blend = (1.0 + x / 30.0).clamp(0.0, 1.0);
                        let z = wave + (edge[j].0 - wave) * blend * blend;
                        // (Far out, the waves fade into the distance: the eye can't see them.)
                        let z = z * (1.0 + x / FAR * 3.0).max(0.0);
                        // (The floor goes on down, a metre in twenty, so the turquoise over the
                        // sand gives way to the deep sea's blue gradually.)
                        (x, (z, d0 - x * 0.05, 0.0))
                    } else {
                        ((k - far_cols) as f32 * dx + 0.5 * dx, grid[j * NX + k - far_cols])
                    };
                    sea.vertices.push(Vertex { pos: [x, y, z], normal: [0.0, 0.0, 1.0], uv: [depth, foam] });
                }
            }
            for jj in 0..rows.len() as u32 - 1 {
                for k in 0..cols as u32 - 1 {
                    let a = jj * cols as u32 + k;
                    let b = a + cols as u32;
                    sea.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
                }
            }
            smooth_normals(&mut sea);
        }
        let shader = Sea { mvp: st.view_proj(), eye: st.eye, light: l, lit, tiles, time };
        st.draw(&shader, &Pipeline::SOLID, &sea.vertices, Some(&sea.indices));
        // Spray in the air.
        if water == Water::Surf {
            let mut drops = Batch::default();
            for (j, s) in self.spray.iter().enumerate() {
                for (k, d) in s.drops.iter().enumerate() {
                    let jitter = (unit(hash((j * 977 + k) as u32)) - 0.5) * dy;
                    for &c in &copies {
                        let y = (j as f32 + 0.5) * dy + jitter + c * W;
                        let r = real::sqrtf(d.size) * 0.9;
                        drops.add(&self.ball, &Mat4::translate([d.p[0], y, d.p[1]]).mul(&Mat4::scale([r, r, r])));
                    }
                }
            }
            if !drops.mesh.indices.is_empty() {
                let foam: V3 = core::array::from_fn(|c| (l.round[c] * 1.2 + l.sun_col[c] * 0.6).min(1.0));
                st.put(&drops.mesh, &Mat4::IDENTITY, &Look::plain(tint(foam)).clear(0.8).shiny(0.5));
            }
        }
        view::finish(st, out, w, h, mark);
    }

    fn press(&mut self, _x: f32, _y: f32) {}

    fn drag(&mut self, a: (f32, f32), b: (f32, f32), _dt: f32) {
        // Turning to look along the beach.
        let w = self.view.0.max(1) as f32;
        self.yaw = (self.yaw + (b.0 - a.0) / w * 1.6).clamp(-1.1, 1.1);
    }

    fn buttons(&self) -> Vec<(&'static str, bool)> {
        let water = match self.water {
            Water::Surf => "Water: surf",
            Water::Swell => "Water: swell",
        };
        vec![("Again", false), (water, false), (lights()[self.light].name, false)]
    }

    fn button(&mut self, i: usize) {
        match i {
            0 => {
                let (w, h, water, light, yaw) = (self.view.0, self.view.1, self.water, self.light, self.yaw);
                *self = BeachScene::new(w, h);
                (self.water, self.light, self.yaw) = (water, light, yaw);
            }
            1 => {
                self.water = match self.water {
                    Water::Surf => Water::Swell,
                    Water::Swell => Water::Surf,
                }
            }
            _ => self.light = (self.light + 1) % 4,
        }
    }

    fn hint(&self) -> &'static str {
        match self.water {
            Water::Surf => "Surf feels the beach: waves slow, break and run up the sand. Drag to look along it",
            Water::Swell => "Swell is the open sea's: it doesn't know the beach is there. Drag to look along it",
        }
    }

    fn figures(&self) -> String {
        match self.water {
            Water::Surf => format!("{} strips of {} columns, {} short steps a frame, {} drops of spray", NY, NX, self.steps, self.spray.iter().map(|s| s.drops.len()).sum::<usize>()),
            Water::Swell => format!("{} waves added up at every point", SWELL.len()),
        }
    }
}

/// Each corner's normal: the faces round it added up (bigger faces counting more), one long.
fn smooth_normals(m: &mut Mesh) {
    let mut acc = vec![[0.0f32; 3]; m.vertices.len()];
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let n = math::cross(math::sub(m.vertices[b].pos, m.vertices[a].pos), math::sub(m.vertices[c].pos, m.vertices[a].pos));
        for k in [a, b, c] {
            acc[k] = math::add(acc[k], n);
        }
    }
    for (v, n) in m.vertices.iter_mut().zip(acc) {
        v.normal = math::normalize(if n[2] < 0.0 { math::scale(n, -1.0) } else { n });
    }
}
