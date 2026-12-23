//! Theos's 3D graphics core: Vulkan's model of drawing, carried out by the processor.
//!
//! Theos has no driver for any graphics chip's 3D side, and on most chips can't soon have
//! one. What it can have is the part above the driver, shaped so that a driver (or a program
//! written for another system) fits under or onto it later without anything being
//! reinvented. So this follows Vulkan, the open standard the others are translated to
//! (Direct3D by DXVK and VKD3D, which is how Proton runs Windows games; OpenGL by Zink;
//! WebGPU and Metal share its model), in every rule that decides which pixels come out:
//!
//! - **Stages.** A vertex shader turns each vertex into a clip-space position and up to
//!   four interpolated vectors ("varyings", Vulkan's `Location` outputs); primitives are
//!   assembled, clipped to the view volume, divided by w, moved to the viewport and
//!   rasterized; a fragment shader turns each covered pixel's varyings into a colour; depth
//!   test and blending follow.
//! - **Coordinates.** Clip space as Vulkan's: -w <= x, y <= w with y pointing **down**,
//!   0 <= z <= w. Depth 0 is near. The viewport transform is the specification's.
//! - **Which pixels.** A pixel is covered if its centre is inside the triangle; a centre
//!   exactly on an edge belongs to the triangle whose top or left edge it is (the top-left
//!   rule), so triangles sharing an edge draw each pixel once. Positions are snapped to
//!   1/16 of a pixel and the coverage test is done in whole numbers, so it is exact.
//! - **Facing.** The sign of the triangle's area in framebuffer coordinates, with the
//!   specification's formula; either winding can be front, either side culled.
//! - **Interpolation.** Varyings are perspective-correct (interpolated as v/w and 1/w);
//!   depth is interpolated linearly in screen space, as z/w must be.
//!
//! What stands in for Vulkan's objects: a `Pipeline` is the fixed state of a graphics
//! pipeline (topology, culling, depth, blending); a `Target` is the colour and depth
//! attachments of a render pass; a `Texture` with a `Sampler` is a sampled image; a vertex
//! buffer is a slice of the shader's `Vertex` type and an index buffer a slice of `u32`; a
//! `Shader` is the vertex and fragment stage pair with its uniforms as fields. Shaders are
//! Rust code for now, compiled into Theos like everything else; taking them as SPIR-V (what
//! GLSL and Direct3D's HLSL both compile to) is the next stage, and needs nothing here to
//! change shape.
//!
//! Lines and points (since the 3D Editor): a line covers one pixel per column, or per row
//! if it's steeper, along its longer direction (as Bresenham lines do), its far end left
//! out so the segments of a strip meet without drawing a pixel twice; a point is a square of
//! pixels whose centres are within it. Both are clipped, depth-tested and shaded like
//! triangles, on the core that asks (there are few of them). A constant depth bias moves a
//! primitive's depth before the test (edges drawn over the faces they belong to).
//!
//! Multisampling (VK_SAMPLE_COUNT_4_BIT, `Target::multisampled`): four places in each pixel
//! at Vulkan's standard positions, each with its own depth and colour; a pixel a triangle
//! covers any of is shaded once (at its centre, or at a covered sample when the centre is
//! outside: centroid), and what comes out goes to the samples it covers and passes the depth
//! test at. `Resolve` then averages each pixel's four, in linear light, so edges are smooth
//! while things move. Textures have smaller copies (mipmaps) and anisotropic filtering.
//!
//! Not here yet: SPIR-V shaders, stencil, several colour attachments, a graphics chip doing
//! any of it.
//!
//! The work is spread over the processor's cores: vertices are shaded in chunks, then the
//! picture is cut into horizontal bands and each core rasterizes whole bands, every
//! triangle in the order it was drawn, so the result doesn't depend on how many cores took
//! part. Triangles are clipped and set up a part of them a core too.
//!
//! How a triangle is drawn quickly: depth, 1/w and every varying over w are planes across
//! the screen, worked out once a triangle (in double precision, from whole-number edge
//! values), so a pixel's values are a multiplication and an addition away. Each row is a
//! span of pixels found by stepping where the edges cross (no division a row, no pixel
//! tested outside it); with samples, only the pixels the edges cross test each sample. A
//! shader that can (`Shader::RUNS`) colours up to 64 pixels of a row in one call, four at a
//! time (`math::f4`: NEON or SSE2), and their depths are tested and written four at a time;
//! other shaders get a call a pixel. Depth is the same number whichever way a pixel is
//! drawn (the plane every 64 pixels, single-precision steps between), so something drawn
//! over the same triangles another way meets them exactly. This file uses nothing of the kernel but `alloc` and `real`: `tools/g3dtest` runs
//! it on another computer and checks the rules above pixel by pixel.

// (The whole of the model is here, and `tools/g3dtest` checks all of it; Theos's own first
// user, the 3D Viewer, needs only part.)
#![allow(dead_code)]

use alloc::vec;
use alloc::vec::Vec;

pub mod math;
pub mod mesh;
pub mod path;
pub mod pbr;
pub mod poly;
pub mod post;
pub mod rt;
pub mod shade;
pub mod simplify;
pub mod stage;
pub mod chip;

pub type V4 = [f32; 4];
/// How many interpolated vectors a shader may pass from vertex to fragment stage.
pub const MAX_VARYINGS: usize = 4;
pub type Varyings = [V4; MAX_VARYINGS];

/// Which side of a triangle isn't drawn (VkCullModeFlags).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cull {
    None,
    Back,
    Front,
}

/// VkCompareOp, for the depth test.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Compare {
    Never,
    Less,
    Equal,
    LessOrEqual,
    Greater,
    NotEqual,
    GreaterOrEqual,
    Always,
}

impl Compare {
    fn pass(self, new: f32, old: f32) -> bool {
        match self {
            Compare::Never => false,
            Compare::Less => new < old,
            Compare::Equal => new == old,
            Compare::LessOrEqual => new <= old,
            Compare::Greater => new > old,
            Compare::NotEqual => new != old,
            Compare::GreaterOrEqual => new >= old,
            Compare::Always => true,
        }
    }
}

/// How a fragment's colour meets what's there (the common VkPipelineColorBlendAttachmentState
/// settings).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Blend {
    /// Replaces it.
    Opaque,
    /// Source alpha over it.
    Alpha,
    /// Added to it.
    Add,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Topology {
    TriangleList,
    TriangleStrip,
    /// Two vertices a line; each vertex joined to the next.
    LineList,
    LineStrip,
    PointList,
}

/// A graphics pipeline's fixed state.
#[derive(Clone, Copy, Debug)]
pub struct Pipeline {
    pub topology: Topology,
    pub cull: Cull,
    /// Counter-clockwise triangles (in framebuffer coordinates, as Vulkan measures) are the
    /// front ones; otherwise clockwise ones.
    pub front_ccw: bool,
    pub depth_test: bool,
    pub depth_write: bool,
    pub depth_compare: Compare,
    pub blend: Blend,
    /// Added to every fragment's depth before the test (negative: nearer). In depth units,
    /// a simpler form of Vulkan's depthBiasConstantFactor.
    pub depth_bias: f32,
    /// Lines' width and points' size, in pixels.
    pub line_width: f32,
    pub point_size: f32,
    /// Opaque fragments' alpha goes into the colour attachment's top byte (as an A8R8G8B8
    /// attachment keeps it); otherwise it's set to 255. Blending leaves the top byte as it
    /// was (what's under a see-through thing keeps its own). (The stage keeps how much of
    /// each pixel's light comes from its lamp there.)
    pub write_alpha: bool,
}

impl Pipeline {
    /// Solid things whose triangles go counter-clockwise seen from outside (as model files
    /// have them), through a `math::Mat4::perspective` camera.
    pub const SOLID: Pipeline = Pipeline { topology: Topology::TriangleList, cull: Cull::Back, front_ccw: true, depth_test: true, depth_write: true, depth_compare: Compare::Less, blend: Blend::Opaque, depth_bias: 0.0, line_width: 1.0, point_size: 1.0, write_alpha: false };
    /// Lines over solid things: depth-tested, not written, pulled a little nearer.
    pub const OVERLAY_LINES: Pipeline = Pipeline { topology: Topology::LineList, cull: Cull::None, front_ccw: true, depth_test: true, depth_write: false, depth_compare: Compare::LessOrEqual, blend: Blend::Opaque, depth_bias: -0.0002, line_width: 1.0, point_size: 1.0, write_alpha: false };
}

/// Where in the target the picture goes (VkViewport), in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

impl Viewport {
    pub fn whole(t: &Target) -> Viewport {
        Viewport { x: 0.0, y: 0.0, w: t.w as f32, h: t.h as f32, min_depth: 0.0, max_depth: 1.0 }
    }
}

/// What's drawn onto: rows of X8R8G8B8 pixels, and depth values if there's a depth test.
/// With `samples` 4 each pixel has four of each, side by side (`resolve` makes the picture);
/// `color` may be empty when only depth is wanted (a shadow map).
pub struct Target<'a> {
    pub w: usize,
    pub h: usize,
    /// Samples a pixel: 1, or 4 (multisampling).
    pub samples: usize,
    pub color: &'a mut [u32],
    pub depth: Option<&'a mut [f32]>,
    /// Light instead of screen colours: a floating-point attachment (as Vulkan's
    /// R32G32B32_SFLOAT), red, green and blue with no upper limit. When it's there the
    /// fragment stage's colours go here unclamped (and blend here), `color` is left alone,
    /// and `post` develops the light into a picture afterwards.
    pub hdr: Option<&'a mut [math::V3]>,
}

impl<'a> Target<'a> {
    /// Screen colours and, if wanted, depth.
    pub fn new(w: usize, h: usize, color: &'a mut [u32], depth: Option<&'a mut [f32]>) -> Target<'a> {
        Target { w, h, samples: 1, color, depth, hdr: None }
    }

    /// Four samples a pixel: `color` and `depth` hold `w * h * 4` values, a pixel's four
    /// together (`Resolve` averages them into a picture).
    pub fn multisampled(w: usize, h: usize, color: &'a mut [u32], depth: Option<&'a mut [f32]>) -> Target<'a> {
        Target { w, h, samples: 4, color, depth, hdr: None }
    }

    pub fn clear(&mut self, color: Option<u32>, depth: Option<f32>) {
        if let Some(c) = color {
            self.color.fill(c);
        }
        if let (Some(d), Some(buf)) = (depth, self.depth.as_deref_mut()) {
            buf.fill(d);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Address {
    Repeat,
    ClampToEdge,
}

#[derive(Clone, Copy, Debug)]
pub struct Sampler {
    pub filter: Filter,
    pub address: Address,
    /// Up to this many samples along the direction a slanted surface squeezes the image in
    /// (VkSamplerCreateInfo's maxAnisotropy; 0 or 1: none). Only with smaller copies
    /// (`Texture::with_mips`) and `sample_grad`.
    pub anisotropy: u8,
}

impl Sampler {
    pub const fn new(filter: Filter, address: Address) -> Sampler {
        Sampler { filter, address, anisotropy: 1 }
    }
}

/// An image to sample: rows of A8R8G8B8 pixels (sRGB, as pictures are stored).
pub struct Texture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    /// Smaller copies, each half the size of the one before, down to one pixel (the mip
    /// levels after the first): what a surface far away or seen at a slant is sampled from.
    pub mips: Vec<Texture>,
}

impl Texture {
    pub fn new(w: usize, h: usize, px: Vec<u32>) -> Texture {
        Texture { w, h, px, mips: Vec::new() }
    }

    /// Make the smaller copies: each pixel the average of the four it stands for, taken in
    /// linear light (averaging the stored sRGB values would darken fine patterns).
    pub fn with_mips(mut self) -> Texture {
        let to: Vec<f32> = (0..256).map(|k| pbr::srgb_to_linear(k as f32 / 255.0)).collect();
        let back = |v: f32| (pbr::linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0 + 0.5) as u32;
        self.mips.clear();
        let (mut w, mut h) = (self.w, self.h);
        let mut src = self.px.clone();
        while w > 1 || h > 1 {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut px = Vec::with_capacity(nw * nh);
            for y in 0..nh {
                for x in 0..nw {
                    let mut sum = [0.0f32; 4];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = src[(y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)];
                        sum[0] += to[((p >> 16) & 255) as usize];
                        sum[1] += to[((p >> 8) & 255) as usize];
                        sum[2] += to[(p & 255) as usize];
                        sum[3] += (p >> 24) as f32;
                    }
                    px.push(((sum[3] / 4.0 + 0.5) as u32) << 24 | back(sum[0] / 4.0) << 16 | back(sum[1] / 4.0) << 8 | back(sum[2] / 4.0));
                }
            }
            src = px.clone();
            self.mips.push(Texture { w: nw, h: nh, px, mips: Vec::new() });
            (w, h) = (nw, nh);
        }
        self
    }

    fn level(&self, k: usize) -> &Texture {
        if k == 0 { self } else { &self.mips[(k - 1).min(self.mips.len() - 1)] }
    }

    /// The colour at (u, v) where the image is changing by `ddx` and `ddy` (in u and v) from
    /// one pixel of the screen to the next across and down (GLSL's `textureGrad`): from the
    /// two copies whose pixels come nearest the screen's in size, blended (trilinear), and
    /// with `anisotropy` several of those along the direction the image is squeezed most,
    /// so a floor running into the distance stays sharp instead of blurring.
    pub fn sample_grad(&self, s: Sampler, u: f32, v: f32, ddx: [f32; 2], ddy: [f32; 2]) -> V4 {
        if self.mips.is_empty() || s.filter == Filter::Nearest {
            return self.sample(s, u, v);
        }
        // How many of the image's pixels a screen pixel spans, each way.
        let (ax, ay) = ([ddx[0] * self.w as f32, ddx[1] * self.h as f32], [ddy[0] * self.w as f32, ddy[1] * self.h as f32]);
        let (lx, ly) = (real::sqrtf(ax[0] * ax[0] + ax[1] * ax[1]), real::sqrtf(ay[0] * ay[0] + ay[1] * ay[1]));
        let (major, minor, along) = if lx >= ly { (lx, ly, ddx) } else { (ly, lx, ddy) };
        let taps = if s.anisotropy > 1 && minor > 0.0 { real::ceilf((major / minor).min(s.anisotropy as f32)) as usize } else { 1 }.max(1);
        let span = (major / taps as f32).max(1e-8);
        let lod = (real::log2f(span)).clamp(0.0, self.mips.len() as f32);
        let (l0, f) = (real::floorf(lod) as usize, lod - real::floorf(lod));
        let mut sum = [0.0f32; 4];
        for k in 0..taps {
            let t = (k as f32 + 0.5) / taps as f32 - 0.5;
            let (uu, vv) = (u + along[0] * t, v + along[1] * t);
            let a = self.level(l0).sample(s, uu, vv);
            let c = if f > 0.0 {
                let b = self.level(l0 + 1).sample(s, uu, vv);
                core::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
            } else {
                a
            };
            for i in 0..4 {
                sum[i] += c[i];
            }
        }
        sum.map(|c| c / taps as f32)
    }

    fn texel(&self, x: i32, y: i32, address: Address) -> V4 {
        let wrap = |v: i32, n: i32| match address {
            Address::Repeat => v.rem_euclid(n),
            Address::ClampToEdge => v.clamp(0, n - 1),
        };
        let p = self.px[wrap(y, self.h as i32) as usize * self.w + wrap(x, self.w as i32) as usize];
        [((p >> 16) & 255) as f32 / 255.0, ((p >> 8) & 255) as f32 / 255.0, (p & 255) as f32 / 255.0, (p >> 24) as f32 / 255.0]
    }

    /// The colour at (u, v), each running 0 to 1 across the image (texel centres at half
    /// steps, as Vulkan samples).
    pub fn sample(&self, s: Sampler, u: f32, v: f32) -> V4 {
        if self.w == 0 || self.h == 0 {
            return [0.0; 4];
        }
        let (x, y) = (u * self.w as f32, v * self.h as f32);
        // (A spot that isn't a number, or is absurdly far off, has nothing at it: a shader
        // can come to hand one over, by dividing by nought, and the whole numbers below
        // would run over. Found by the made-up shaders of `shadecheck.rs`.)
        if !(x.abs() < 1e9 && y.abs() < 1e9) {
            return [0.0; 4];
        }
        if s.filter == Filter::Nearest {
            return self.texel(real::floorf(x) as i32, real::floorf(y) as i32, s.address);
        }
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (real::floorf(x), real::floorf(y));
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let (a, b, c, d) = (self.texel(x0, y0, s.address), self.texel(x0 + 1, y0, s.address), self.texel(x0, y0 + 1, s.address), self.texel(x0 + 1, y0 + 1, s.address));
        core::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }
}

/// The two programmable stages, with whatever they need (matrices, lights, textures: the
/// uniforms) as the implementing type's fields.
pub trait Shader: Sync {
    /// One element of the vertex buffer.
    type Vertex: Sync;
    /// How many of the varyings are used (the rest aren't interpolated).
    const VARYINGS: usize;
    /// The vertex stage: the clip-space position (Vulkan's `gl_Position`), and the varyings.
    fn vertex(&self, v: &Self::Vertex, out: &mut Varyings) -> V4;
    /// The fragment stage: red, green, blue and alpha from 0 to 1, or None to draw nothing
    /// (`discard`). `front`: the triangle faces the viewer (`gl_FrontFacing`).
    fn fragment(&self, varyings: &Varyings, front: bool) -> Option<V4>;
    /// The fragment stage wants to know how fast the varyings change from one pixel to the
    /// next (GLSL's `dFdx` and `dFdy`, which is how a texture's level is chosen): then
    /// `fragment_d` is called instead of `fragment`. They're worked out exactly from the
    /// triangle, not from neighbouring pixels.
    const DERIVATIVES: bool = false;
    fn fragment_d(&self, varyings: &Varyings, _dx: &Varyings, _dy: &Varyings, front: bool) -> Option<V4> {
        self.fragment(varyings, front)
    }
    /// The shader colours runs of pixels along a row itself (`run`), which is much quicker
    /// than a call a pixel: used where a triangle covers pixels whole and the drawing is
    /// opaque onto screen colours (or onto depth alone, when `run` isn't even called: such a
    /// shader must not discard there). Everything else still goes through `fragment`, and the
    /// two must agree.
    const RUNS: bool = false;
    /// Screen colours (A8R8G8B8, as `blend` packs an opaque fragment: the top byte the alpha
    /// if `write_alpha`, else 255) for the pixels of `r` whose bit in `wanted` is set (bit k:
    /// the k-th, in `out[k]`). Returns which of them it coloured; one left out is discarded.
    /// `out` holds a multiple of four pixels (the run's, rounded up), and the others in it may
    /// be written too, to no effect.
    fn run(&self, _r: &Run, _wanted: u64, _out: &mut [u32], _write_alpha: bool) -> u64 {
        0
    }
}

/// Up to 64 pixels in a row for `Shader::run`: at the first one's centre the varyings over w
/// and 1/w, and how each changes a pixel to the right (`dx`) and a pixel down (`dy`, for
/// derivatives). The k-th pixel's varyings are `(var + k * dx) / (iw + k * iw_dx)`.
pub struct Run<'a> {
    pub var: Varyings,
    pub dx: &'a Varyings,
    pub dy: &'a Varyings,
    pub iw: f32,
    pub iw_dx: f32,
    pub iw_dy: f32,
    pub front: bool,
}

/// What one draw call did.
#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    /// Primitives (triangles, lines or points) handed in, and those left after clipping and
    /// culling.
    pub triangles: u32,
    pub drawn: u32,
}

// ---- spreading work over the cores -------------------------------------------------------

/// Give the renderer something to spread its work with (in the kernel: `smp::run`): the
/// mathematics core's runner, shared with the voice.
pub fn set_runner(run: fn(usize, &(dyn Fn(usize) + Sync)), threads: usize) {
    crate::math::par::set_runner(run, threads);
}

fn run(n: usize, f: &(dyn Fn(usize) + Sync)) {
    crate::math::par::run(n, f);
}

/// A pointer several cores write through, each to its own part.
struct Shared<T>(*mut T);
unsafe impl<T> Sync for Shared<T> {}

// ---- drawing -----------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Shaded {
    pos: V4,
    var: Varyings,
}

/// A triangle ready to rasterize. Its three edge functions (from corners in 1/16 pixels; each
/// grows towards the inside, edge k opposite corner k) at the centre of its box's first
/// pixel, less 1 for an edge that isn't a top or left one (a place exactly on such an edge
/// isn't the triangle's), and the edges' own steps: a pixel to the right takes `dy * 16`
/// off, a pixel down adds `dx * 16`. Depth, 1/w and each varying over w are planes (all three are straight
/// across the screen): the value at that pixel's centre, its change a pixel to the right, and
/// a pixel down.
struct Tri {
    e: [i64; 3],
    dx: [i64; 3],
    dy: [i64; 3],
    z: [f64; 3],
    iw: [f32; 3],
    v: Varyings,
    vdx: Varyings,
    vdy: Varyings,
    front: bool,
    /// Pixels it can touch: x0, y0 (inclusive), x1, y1 (exclusive).
    bbox: [i32; 4],
}

const SUB: f32 = 16.0;

/// Draw triangles from `vertices` (taken three at a time, or as `indices` say).
pub fn draw<S: Shader>(t: &mut Target, vp: &Viewport, pipe: &Pipeline, shader: &S, vertices: &[S::Vertex], indices: Option<&[u32]>) -> Stats {
    let mut stats = Stats::default();
    let ns = if t.samples == 4 { 4 } else { 1 };
    let pixels = t.w * t.h * ns;
    let has_depth = t.depth.as_ref().is_some_and(|d| d.len() >= pixels);
    let has_light = t.hdr.as_ref().is_some_and(|h| h.len() >= pixels);
    // (No colour attachment at all is allowed with depth: a shadow map.)
    let has_color = t.color.len() >= pixels;
    if t.w == 0 || t.h == 0 || vertices.is_empty() || !(has_color || has_light || (t.color.is_empty() && has_depth)) {
        return stats;
    }
    // Where colours go: light if there's a floating-point attachment, else screen pixels.
    let hdr = t.hdr.as_deref_mut().filter(|h| h.len() >= pixels).map(|h| h.as_mut_ptr());
    let att = Attach {
        width: t.w,
        samples: ns,
        color: if has_color { t.color.as_mut_ptr() } else { core::ptr::null_mut() },
        light: hdr,
        depth: t.depth.as_deref_mut().filter(|d| d.len() >= pixels).map(|d| d.as_mut_ptr()),
    };
    let nv = S::VARYINGS.min(MAX_VARYINGS);
    // The vertex stage, each vertex once, a chunk a core.
    let mut shaded = vec![Shaded { pos: [0.0; 4], var: [[0.0; 4]; MAX_VARYINGS] }; vertices.len()];
    {
        const CHUNK: usize = 2048;
        let out = Shared(shaded.as_mut_ptr());
        run(vertices.len().div_ceil(CHUNK), &|c| {
            let out = &out;
            for i in c * CHUNK..((c + 1) * CHUNK).min(vertices.len()) {
                let mut var = [[0.0; 4]; MAX_VARYINGS];
                let pos = shader.vertex(&vertices[i], &mut var);
                unsafe { out.0.add(i).write(Shaded { pos, var }) };
            }
        });
    }
    // Assembly: clip, divide, move to the viewport, cull.
    let count = indices.map_or(vertices.len(), |i| i.len());
    let index = |k: usize| indices.map_or(k, |i| i[k] as usize);
    let scissor = [(real::floorf(vp.x) as i32).max(0), (real::floorf(vp.y) as i32).max(0), (real::ceilf(vp.x + vp.w) as i32).min(t.w as i32), (real::ceilf(vp.y + vp.h) as i32).min(t.h as i32)];
    if matches!(pipe.topology, Topology::LineList | Topology::LineStrip | Topology::PointList) {
        let mut out = Small { scissor, att };
        match pipe.topology {
            Topology::PointList => {
                for k in 0..count {
                    let i = index(k);
                    if i < shaded.len() {
                        stats.triangles += 1;
                        stats.drawn += point(&shaded[i], nv, vp, pipe, shader, &mut out) as u32;
                    }
                }
            }
            _ => {
                let nlines = if pipe.topology == Topology::LineList { count / 2 } else { count.saturating_sub(1) };
                for n in 0..nlines {
                    let (a, b) = if pipe.topology == Topology::LineList { (index(n * 2), index(n * 2 + 1)) } else { (index(n), index(n + 1)) };
                    if a < shaded.len() && b < shaded.len() {
                        stats.triangles += 1;
                        stats.drawn += line(&shaded[a], &shaded[b], nv, vp, pipe, shader, &mut out) as u32;
                    }
                }
            }
        }
        return stats;
    }
    let ntri = match pipe.topology {
        Topology::TriangleStrip => count.saturating_sub(2),
        _ => count / 3,
    };
    // Assembly, a part of the triangles a core: each part's list in the order drawn.
    const PART: usize = 256;
    let nparts = ntri.div_ceil(PART);
    let mut parts: Vec<(Vec<Tri>, u32)> = (0..nparts).map(|_| (Vec::new(), 0)).collect();
    {
        let out = Shared(parts.as_mut_ptr());
        let (shaded, index) = (&shaded, &index);
        run(nparts, &|p| {
            // SAFETY: each part is written by the one call that has its number.
            let (list, seen) = unsafe { &mut *(&out).0.add(p) };
            for n in p * PART..((p + 1) * PART).min(ntri) {
                let ids = match pipe.topology {
                    // Every other triangle of a strip is wound the other way round.
                    Topology::TriangleStrip if n % 2 == 1 => [index(n + 1), index(n), index(n + 2)],
                    Topology::TriangleStrip => [index(n), index(n + 1), index(n + 2)],
                    _ => [index(n * 3), index(n * 3 + 1), index(n * 3 + 2)],
                };
                if ids.iter().any(|&i| i >= shaded.len()) {
                    continue;
                }
                *seen += 1;
                let corners = [shaded[ids[0]], shaded[ids[1]], shaded[ids[2]]];
                let mut poly = [corners[0]; 9];
                let sides = clip(&corners, nv, &mut poly);
                for k in 1..sides.saturating_sub(1) {
                    if let Some(tri) = setup(&[poly[0], poly[k], poly[k + 1]], nv, vp, pipe, scissor, ns == 4) {
                        list.push(tri);
                    }
                }
            }
        });
    }
    stats.triangles = parts.iter().map(|p| p.1).sum();
    stats.drawn = parts.iter().map(|p| p.0.len() as u32).sum();
    if stats.drawn == 0 {
        return stats;
    }
    // Bands of rows, each rasterized by one core, its triangles in the order drawn (a
    // triangle's number: its part, then its place there; a part has at most 7 * PART).
    let band_h = (t.h / (crate::math::par::threads() * 4).max(1)).clamp(16, 128);
    let nbands = t.h.div_ceil(band_h);
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); nbands];
    for (p, (list, _)) in parts.iter().enumerate() {
        for (k, tri) in list.iter().enumerate() {
            for b in tri.bbox[1] as usize / band_h..=((tri.bbox[3] - 1) as usize / band_h).min(nbands - 1) {
                bins[b].push((p as u32) << 11 | k as u32);
            }
        }
    }
    let h = t.h;
    let parts = &parts;
    run(nbands, &|b| {
        let rows = ((b * band_h) as i32, ((b + 1) * band_h).min(h) as i32);
        for &k in &bins[b] {
            let tri = &parts[(k >> 11) as usize].0[(k & 0x7FF) as usize];
            if ns == 4 {
                raster::<S, 4>(tri, nv, pipe, shader, rows, &att);
            } else {
                raster::<S, 1>(tri, nv, pipe, shader, rows, &att);
            }
        }
    });
    stats
}

/// The vertex stage and the assembly without the drawing, for something else to fill the
/// triangles in (the graphics chip). `corner` is told every corner on the screen: x and y in
/// pixels, z from 0 (near) to 1, one over its distance, and its varyings as the vertex stage
/// left them (not divided). First each of `vertices` in turn (one behind the camera as
/// nothing: no triangle told of uses it), then the new corners of triangles the view's edges
/// cut. `triangle` is told each triangle left after clipping and culling, as three corner
/// numbers in the order the corners were told, and whether it faces the viewer. Which
/// triangles are left is as `draw` has it (a triangle list's). Answers how many triangles
/// were looked at.
pub fn assemble<S: Shader>(vp: &Viewport, pipe: &Pipeline, shader: &S, vertices: &[S::Vertex], indices: &[u32], corner: &mut dyn FnMut([f32; 4], &Varyings), triangle: &mut dyn FnMut([u32; 3], bool)) -> u32 {
    let nv = S::VARYINGS.min(MAX_VARYINGS);
    let mut shaded = vec![Shaded { pos: [0.0; 4], var: [[0.0; 4]; MAX_VARYINGS] }; vertices.len()];
    {
        const CHUNK: usize = 2048;
        let out = Shared(shaded.as_mut_ptr());
        run(vertices.len().div_ceil(CHUNK), &|c| {
            let out = &out;
            for i in c * CHUNK..((c + 1) * CHUNK).min(vertices.len()) {
                let mut var = [[0.0; 4]; MAX_VARYINGS];
                let pos = shader.vertex(&vertices[i], &mut var);
                // SAFETY: each chunk writes only its own vertices.
                unsafe { out.0.add(i).write(Shaded { pos, var }) };
            }
        });
    }
    // The viewport transform, as `setup` has it.
    let place = |p: &V4| -> [f32; 4] {
        if !(p[3] > 0.0) {
            return [0.0; 4];
        }
        let iw = 1.0 / p[3];
        [vp.x + (p[0] * iw + 1.0) * 0.5 * vp.w, vp.y + (p[1] * iw + 1.0) * 0.5 * vp.h, vp.min_depth + p[2] * iw * (vp.max_depth - vp.min_depth), iw]
    };
    // Whether a triangle on the screen is drawn, and which way it faces (from its corners in
    // 1/16 pixels, as the drawing rounds them).
    let facing = |a: &[f32; 4], b: &[f32; 4], c: &[f32; 4]| -> Option<bool> {
        let r = |v: f32| real::roundf(v * SUB) as i64;
        let area2 = (r(b[0]) - r(a[0])) * (r(c[1]) - r(a[1])) - (r(c[0]) - r(a[0])) * (r(b[1]) - r(a[1]));
        if area2 == 0 {
            return None;
        }
        let front = (area2 < 0) == pipe.front_ccw;
        match pipe.cull {
            Cull::Back if !front => None,
            Cull::Front if front => None,
            _ => Some(front),
        }
    };
    let inside = |p: &V4| p[3] + p[0] >= 0.0 && p[3] - p[0] >= 0.0 && p[3] + p[1] >= 0.0 && p[3] - p[1] >= 0.0 && p[2] >= 0.0 && p[3] - p[2] >= 0.0 && p[3] > 0.0;
    let placed: Vec<[f32; 4]> = shaded.iter().map(|s| place(&s.pos)).collect();
    for (s, at) in shaded.iter().zip(&placed) {
        corner(*at, &s.var);
    }
    let mut next = shaded.len() as u32;
    let mut seen = 0;
    for t in indices.chunks_exact(3) {
        let ids = [t[0] as usize, t[1] as usize, t[2] as usize];
        if ids.iter().any(|&i| i >= shaded.len()) {
            continue;
        }
        seen += 1;
        // Wholly in view (the usual case): its own corners.
        if ids.iter().all(|&i| inside(&shaded[i].pos)) {
            if let Some(front) = facing(&placed[ids[0]], &placed[ids[1]], &placed[ids[2]]) {
                triangle([t[0], t[1], t[2]], front);
            }
            continue;
        }
        let corners = [shaded[ids[0]], shaded[ids[1]], shaded[ids[2]]];
        let mut poly = [corners[0]; 9];
        let sides = clip(&corners, nv, &mut poly);
        if sides < 3 {
            continue;
        }
        let at: [[f32; 4]; 9] = core::array::from_fn(|k| if k < sides { place(&poly[k].pos) } else { [0.0; 4] });
        let mut told = false;
        for k in 1..sides - 1 {
            if poly[0].pos[3] > 0.0 && poly[k].pos[3] > 0.0 && poly[k + 1].pos[3] > 0.0 {
                if let Some(front) = facing(&at[0], &at[k], &at[k + 1]) {
                    if !told {
                        for j in 0..sides {
                            corner(at[j], &poly[j].var);
                        }
                        told = true;
                    }
                    triangle([next, next + k as u32, next + k as u32 + 1], front);
                }
            }
        }
        if told {
            next += sides as u32;
        }
    }
    seen
}

/// Where a draw's fragments go: colour (screen pixels; null when there's none), light,
/// depth, and how many samples a pixel has (they lie side by side).
#[derive(Clone, Copy)]
struct Attach {
    width: usize,
    samples: usize,
    color: *mut u32,
    light: Option<*mut math::V3>,
    depth: Option<*mut f32>,
}
// SAFETY: each core writes only the rows of its own band (lines and points: the calling core).
unsafe impl Sync for Attach {}

impl Attach {
    /// A fragment's colour into sample `at`.
    #[inline(always)]
    fn put(&self, pipe: &Pipeline, at: usize, c: V4) {
        unsafe {
            match self.light {
                Some(l) => blend_light(pipe.blend, c, &mut *l.add(at)),
                None if !self.color.is_null() => {
                    let p = self.color.add(at);
                    *p = blend(pipe.blend, c, *p, pipe.write_alpha);
                }
                None => {}
            }
        }
    }
}

/// Vulkan's standard places for four samples in a pixel (VK_SAMPLE_COUNT_4_BIT: 0.375, 0.125;
/// 0.875, 0.375; 0.125, 0.625; 0.625, 0.875 of the way across and down), from its centre, in
/// 1/16 pixels.
pub const SAMPLES4: [(i32, i32); 4] = [(-2, -6), (6, -2), (-6, 2), (2, 6)];

/// Where along each row all three edge functions (each with an offset) are at least 0, row
/// after row, with no division a row: the place an edge crosses a row is kept as a whole
/// number and a remainder, and both move by the same amount every row (the way a line is
/// drawn with whole numbers).
struct Spans {
    /// What each edge gives: 0 nothing along the row (it's flat: the whole row is in or
    /// out), 1 the row's end, 2 its start.
    kind: [u8; 3],
    /// The crossing, `n / d` rounded down, as that and what's left over; a row's change.
    q: [i64; 3],
    r: [i64; 3],
    dq: [i64; 3],
    dr: [i64; 3],
    d: [i64; 3],
    /// A flat edge's value, and a row's change in it.
    a: [i64; 3],
    da: [i64; 3],
}

impl Spans {
    /// Edge k is `row[k] + off[k]` at the first pixel of the first row; a pixel to the right
    /// takes `dy[k] * 16` off it, a row down adds `dx[k] * 16`.
    fn new(row: &[i64; 3], dx: &[i64; 3], dy: &[i64; 3], off: &[i64; 3]) -> Spans {
        let mut s = Spans { kind: [0; 3], q: [0; 3], r: [0; 3], dq: [0; 3], dr: [0; 3], d: [1; 3], a: [0; 3], da: [0; 3] };
        for k in 0..3 {
            let (a, b, da) = (row[k] + off[k], dy[k] * 16, dx[k] * 16);
            // a - b t >= 0 while t <= a / b (b > 0), or from t >= -a / |b| rounded up on.
            let (n, dn) = if b > 0 {
                s.kind[k] = 1;
                (a, da)
            } else if b < 0 {
                s.kind[k] = 2;
                (-a - b - 1, -da)
            } else {
                (s.a[k], s.da[k]) = (a, da);
                continue;
            };
            s.d[k] = b.abs();
            (s.q[k], s.r[k]) = (n.div_euclid(s.d[k]), n.rem_euclid(s.d[k]));
            (s.dq[k], s.dr[k]) = (dn.div_euclid(s.d[k]), dn.rem_euclid(s.d[k]));
        }
        s
    }

    /// This row's pixels within `lo..hi`: from the first up to (not including) the second;
    /// (0, 0) if none. `x0`: the pixel the edges were given at.
    #[inline(always)]
    fn row(&self, lo: i32, hi: i32, x0: i32) -> (i32, i32) {
        let (mut lo, mut hi) = (lo as i64, hi as i64);
        for k in 0..3 {
            match self.kind[k] {
                1 => hi = hi.min(x0 as i64 + self.q[k] + 1),
                2 => lo = lo.max(x0 as i64 + self.q[k]),
                _ if self.a[k] < 0 => return (0, 0),
                _ => {}
            }
        }
        if lo >= hi { (0, 0) } else { (lo as i32, hi as i32) }
    }

    /// On to the next row down.
    #[inline(always)]
    fn step(&mut self) {
        for k in 0..3 {
            if self.kind[k] == 0 {
                self.a[k] += self.da[k];
            } else {
                self.q[k] += self.dq[k];
                self.r[k] += self.dr[k];
                if self.r[k] >= self.d[k] {
                    self.r[k] -= self.d[k];
                    self.q[k] += 1;
                }
            }
        }
    }
}

/// Clip a triangle to the view volume (Sutherland and Hodgman's way, a plane at a time).
/// Returns how many corners the result has (0: nothing left), in `out`.
fn clip(tri: &[Shaded; 3], nv: usize, out: &mut [Shaded; 9]) -> usize {
    // How far inside each plane a position is (negative: outside).
    let planes: [fn(&V4) -> f32; 6] = [|p| p[3] + p[0], |p| p[3] - p[0], |p| p[3] + p[1], |p| p[3] - p[1], |p| p[2], |p| p[3] - p[2]];
    let mut n = 3;
    out[..3].copy_from_slice(tri);
    // Wholly inside (the usual case), or wholly outside one plane.
    let mut all_in = true;
    for plane in planes {
        let d = [plane(&tri[0].pos), plane(&tri[1].pos), plane(&tri[2].pos)];
        if d.iter().all(|&v| v < 0.0) {
            return 0;
        }
        all_in &= d.iter().all(|&v| v >= 0.0);
    }
    if all_in {
        return 3;
    }
    let mut buf = [tri[0]; 9];
    for plane in planes {
        if n < 3 {
            return 0;
        }
        let src = *out;
        let mut m = 0;
        for i in 0..n {
            let (a, b) = (&src[i], &src[(i + 1) % n]);
            let (da, db) = (plane(&a.pos), plane(&b.pos));
            if da >= 0.0 && m < 9 {
                buf[m] = *a;
                m += 1;
            }
            if (da >= 0.0) != (db >= 0.0) && m < 9 {
                // Where the edge crosses the plane.
                let f = da / (da - db);
                let mut v = *a;
                for k in 0..4 {
                    v.pos[k] = a.pos[k] + (b.pos[k] - a.pos[k]) * f;
                }
                for j in 0..nv {
                    for k in 0..4 {
                        v.var[j][k] = a.var[j][k] + (b.var[j][k] - a.var[j][k]) * f;
                    }
                }
                buf[m] = v;
                m += 1;
            }
            if m >= 9 {
                break;
            }
        }
        n = m;
        out[..n].copy_from_slice(&buf[..n]);
    }
    if n < 3 { 0 } else { n }
}

/// From clip space to the screen, and the triangle's set-up. None: culled, or covers nothing.
fn setup(c: &[Shaded; 3], nv: usize, vp: &Viewport, pipe: &Pipeline, scissor: [i32; 4], ms: bool) -> Option<Tri> {
    let (mut x, mut y) = ([0i32; 3], [0i32; 3]);
    let (mut z, mut iw) = ([0.0f32; 3], [0.0f32; 3]);
    for i in 0..3 {
        let p = c[i].pos;
        if !(p[3] > 0.0) {
            return None;
        }
        iw[i] = 1.0 / p[3];
        // The viewport transform (Vulkan 1.3, 26.9).
        let xs = vp.x + (p[0] * iw[i] + 1.0) * 0.5 * vp.w;
        let ys = vp.y + (p[1] * iw[i] + 1.0) * 0.5 * vp.h;
        x[i] = real::roundf(xs * SUB) as i32;
        y[i] = real::roundf(ys * SUB) as i32;
        z[i] = vp.min_depth + p[2] * iw[i] * (vp.max_depth - vp.min_depth);
    }
    // Twice the area, signed; Vulkan's area is minus half of it, and a positive one means
    // counter-clockwise.
    let area2 = (x[1] - x[0]) as i64 * (y[2] - y[0]) as i64 - (x[2] - x[0]) as i64 * (y[1] - y[0]) as i64;
    if area2 == 0 {
        return None;
    }
    let front = (area2 < 0) == pipe.front_ccw;
    match pipe.cull {
        Cull::Back if !front => return None,
        Cull::Front if front => return None,
        _ => {}
    }
    // (Wound so the inside is where the edge functions are positive.)
    let order = if area2 < 0 { [0, 2, 1] } else { [0, 1, 2] };
    let (x, y, z, iw) = (order.map(|i| x[i]), order.map(|i| y[i]), order.map(|i| z[i]), order.map(|i| iw[i]));
    // The pixels whose centres (or with samples, any of their samples, up to 6/16 of a pixel
    // from the centre) can be inside.
    let g = if ms { 6 } else { 0 };
    let (xmin, xmax) = (x.iter().min().unwrap() - g, x.iter().max().unwrap() + g);
    let (ymin, ymax) = (y.iter().min().unwrap() - g, y.iter().max().unwrap() + g);
    let bbox = [((xmin - 8) >> 4).max(scissor[0]), ((ymin - 8) >> 4).max(scissor[1]), (((xmax - 8) >> 4) + 1).min(scissor[2]), (((ymax - 8) >> 4) + 1).min(scissor[3])];
    if bbox[0] >= bbox[2] || bbox[1] >= bbox[3] {
        return None;
    }
    // Edge k runs from corner k+1 to corner k+2, opposite corner k. Its function grows
    // towards the inside; a place exactly on it counts only for a top or left edge (1 is
    // taken off the others). Here at the centre of the box's first pixel.
    let mut tie = [0i64; 3];
    let mut tri = Tri { e: [0; 3], dx: [0; 3], dy: [0; 3], z: [0.0; 3], iw: [0.0; 3], v: [[0.0; 4]; MAX_VARYINGS], vdx: [[0.0; 4]; MAX_VARYINGS], vdy: [[0.0; 4]; MAX_VARYINGS], front, bbox };
    let (px, py) = ((bbox[0] * 16 + 8) as i64, (bbox[1] * 16 + 8) as i64);
    for k in 0..3 {
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        tri.dx[k] = (x[b] - x[a]) as i64;
        tri.dy[k] = (y[b] - y[a]) as i64;
        let top_left = tri.dy[k] < 0 || (tri.dy[k] == 0 && tri.dx[k] > 0);
        tie[k] = if top_left { 0 } else { 1 };
        tri.e[k] = tri.dx[k] * (py - y[a] as i64) - tri.dy[k] * (px - x[a] as i64) - tie[k];
    }
    // The planes: corners 0 and 1's weights at that pixel (exact whole numbers over the
    // area), and how they change a pixel to the right and a pixel down. In double precision:
    // a thin sliver's weights are large and nearly cancel.
    let inv_area = 1.0 / (tri.dx[2] * (y[2] - y[0]) as i64 - tri.dy[2] * (x[2] - x[0]) as i64) as f64;
    let (l0, l1) = ((tri.e[0] + tie[0]) as f64 * inv_area, (tri.e[1] + tie[1]) as f64 * inv_area);
    let gx = [-(tri.dy[0] * 16) as f64 * inv_area, -(tri.dy[1] * 16) as f64 * inv_area];
    let gy = [(tri.dx[0] * 16) as f64 * inv_area, (tri.dx[1] * 16) as f64 * inv_area];
    let plane = |a: f32, b: f32, c: f32| -> [f64; 3] {
        let (a, b, c) = (a as f64, b as f64, c as f64);
        [c + l0 * (a - c) + l1 * (b - c), gx[0] * (a - c) + gx[1] * (b - c), gy[0] * (a - c) + gy[1] * (b - c)]
    };
    tri.z = plane(z[0], z[1], z[2]);
    tri.iw = plane(iw[0], iw[1], iw[2]).map(|v| v as f32);
    for j in 0..nv {
        for k in 0..4 {
            let at = |i: usize| c[order[i]].var[j][k] * iw[i];
            let p = plane(at(0), at(1), at(2));
            (tri.v[j][k], tri.vdx[j][k], tri.vdy[j][k]) = (p[0] as f32, p[1] as f32, p[2] as f32);
        }
    }
    Some(tri)
}

/// `Shader::run` done the long way, a pixel at a time through `fragment` (for a shader whose
/// quick way doesn't cover everything it can be set to, and for checking one by the other).
pub fn run_by_fragment<S: Shader>(shader: &S, r: &Run, wanted: u64, out: &mut [u32], write_alpha: bool) -> u64 {
    let nv = S::VARYINGS.min(MAX_VARYINGS);
    let mut drawn = 0;
    for k in 0..out.len().min(64) {
        if wanted >> k & 1 == 0 {
            continue;
        }
        let kf = k as f32;
        let w = 1.0 / (r.iw + kf * r.iw_dx);
        let mut var = [[0.0f32; 4]; MAX_VARYINGS];
        for j in 0..nv {
            for c in 0..4 {
                var[j][c] = (r.var[j][c] + kf * r.dx[j][c]) * w;
            }
        }
        let c = if S::DERIVATIVES {
            let mut ddx = [[0.0f32; 4]; MAX_VARYINGS];
            let mut ddy = [[0.0f32; 4]; MAX_VARYINGS];
            for j in 0..nv {
                for c in 0..4 {
                    ddx[j][c] = (r.dx[j][c] - var[j][c] * r.iw_dx) * w;
                    ddy[j][c] = (r.dy[j][c] - var[j][c] * r.iw_dy) * w;
                }
            }
            shader.fragment_d(&var, &ddx, &ddy, r.front)
        } else {
            shader.fragment(&var, r.front)
        };
        if let Some(c) = c {
            out[k] = blend(Blend::Opaque, c, 0, write_alpha);
            drawn |= 1 << k;
        }
    }
    drawn
}

/// Whether shaders that colour runs of pixels themselves are let to (`Shader::run`): on,
/// unless a check found their pictures differ from the pixel-by-pixel way.
static RUNS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(true);

/// Switch the run-at-a-time way of colouring on or off (off: every pixel through
/// `Shader::fragment`, for checking one against the other).
pub fn use_runs(on: bool) {
    RUNS.store(on, core::sync::atomic::Ordering::Relaxed);
}

/// Rasterize the part of a triangle in rows `rows.0 .. rows.1`, `NS` samples a pixel (made
/// for 1 and 4 separately, so each is as quick as it can be).
fn raster<S: Shader, const NS: usize>(tri: &Tri, nv: usize, pipe: &Pipeline, shader: &S, rows: (i32, i32), att: &Attach) {
    use crate::math::f4;
    let (y0, y1) = (tri.bbox[1].max(rows.0), tri.bbox[3].min(rows.1));
    let (x0, x1) = (tri.bbox[0], tri.bbox[2]);
    if y0 >= y1 {
        return;
    }
    let (dx, dy) = (&tri.dx, &tri.dy);
    let down = (y0 - tri.bbox[1]) as i64 * 16;
    let mut row = [tri.e[0] + dx[0] * down, tri.e[1] + dx[1] * down, tri.e[2] + dx[2] * down];
    let depth = if pipe.depth_test { att.depth } else { None };
    // The samples: each edge's value at each, from the pixel's centre, and depth there.
    let ms = NS == 4;
    let offs: [(i32, i32); NS] = core::array::from_fn(|s| if ms { SAMPLES4[s] } else { (0, 0) });
    let mut off = [[0i64; NS]; 3];
    let (mut most, mut least) = ([0i64; 3], [0i64; 3]);
    for k in 0..3 {
        for (s, &(ox, oy)) in offs.iter().enumerate() {
            off[k][s] = dx[k] * oy as i64 - dy[k] * ox as i64;
        }
        most[k] = off[k].iter().copied().max().unwrap_or(0);
        least[k] = off[k].iter().copied().min().unwrap_or(0);
    }
    let dz: [f32; NS] = core::array::from_fn(|s| (offs[s].0 as f64 / 16.0 * tri.z[1] + offs[s].1 as f64 / 16.0 * tri.z[2]) as f32);
    let dz4: [f32; 4] = core::array::from_fn(|s| if s < NS { dz[s] } else { 0.0 });
    let all = (1u32 << NS) - 1;
    // Depth at a pixel's centre, `rel` pixels right of the box's first: the plane in double
    // precision every 64 pixels, single steps between (so it can be worked out for four
    // pixels at once, and comes out the same whichever way a pixel is drawn).
    let dzx = tri.z[1] as f32;
    let depth_base = |zrow: f64, rel: i32| (zrow + (rel & !63) as f64 * tri.z[1]) as f32 + pipe.depth_bias;
    let depth_at = |zrow: f64, rel: i32| depth_base(zrow, rel) + (rel & 63) as f32 * dzx;
    let (zero, one) = (f4::splat(0.0), f4::splat(1.0));
    // Which of four depths pass against what's there (bit k: the k-th).
    let passes = |z: f4::F4, old: f4::F4| -> u32 {
        let within = f4::bits(f4::and(f4::le(zero, z), f4::le(z, one)));
        within
            & match pipe.depth_compare {
                Compare::Never => 0,
                Compare::Less => !f4::bits(f4::le(old, z)) & 15,
                Compare::Equal => f4::bits(f4::eq(z, old)),
                Compare::LessOrEqual => f4::bits(f4::le(z, old)),
                Compare::Greater => !f4::bits(f4::le(z, old)) & 15,
                Compare::NotEqual => !f4::bits(f4::eq(z, old)) & 15,
                Compare::GreaterOrEqual => f4::bits(f4::le(old, z)),
                Compare::Always => 15,
            }
    };
    // The varyings' planes, four numbers at a time.
    let pv: [f4::F4; MAX_VARYINGS] = core::array::from_fn(|j| f4::load(&tri.v[j], 0));
    let pdx: [f4::F4; MAX_VARYINGS] = core::array::from_fn(|j| f4::load(&tri.vdx[j], 0));
    let pdy: [f4::F4; MAX_VARYINGS] = core::array::from_fn(|j| f4::load(&tri.vdy[j], 0));
    let (iw_dx, iw_dy) = (tri.iw[1], tri.iw[2]);
    // Runs of pixels coloured by the shader itself: opaque screen colours (or depth alone).
    let by_runs = S::RUNS && pipe.blend == Blend::Opaque && att.light.is_none() && RUNS.load(core::sync::atomic::Ordering::Relaxed);
    // Each row's pixels: those where some sample can be inside, and (with samples) those
    // where every one is.
    let mut some = Spans::new(&row, dx, dy, &most);
    let mut every = ms.then(|| Spans::new(&row, dx, dy, &least));
    let mut out = [0u32; 64];
    let mut zs = [0.0f32; 68];
    let mut pass = [0u8; 64];
    // Pixels of a row one at a time, through the fragment stage: `xa` up to `xb`, with the
    // row's edge values, planes and place in the attachments.
    let scan = |xa: i32, xb: i32, row: &[i64; 3], zrow: f64, iwrow: f32, vrow: &[f4::F4; MAX_VARYINGS], line: usize, all_lo: i32, all_hi: i32| {
        // The edge values stepped along the row (a pixel to the right takes dy * 16 off).
        let start = (xa - x0) as i64 * 16;
        let mut next = [row[0] - dy[0] * start, row[1] - dy[1] * start, row[2] - dy[2] * start];
        let stride = [dy[0] * 16, dy[1] * 16, dy[2] * 16];
        for x in xa..xb {
            let e = next;
            next = [e[0] - stride[0], e[1] - stride[1], e[2] - stride[2]];
            let mask = if x >= all_lo && x < all_hi {
                all
            } else {
                let mut m = 0;
                for s in 0..NS {
                    if ((e[0] + off[0][s]) | (e[1] + off[1][s]) | (e[2] + off[2][s])) >= 0 {
                        m |= 1 << s;
                    }
                }
                m
            };
            if mask == 0 {
                continue;
            }
            // Depth at the centre (the plane goes on past the edge), then at each sample.
            let kf = (x - x0) as f32;
            let zc = depth_at(zrow, x - x0);
            let at = (line + x as usize) * NS;
            let pass = match depth {
                None => mask,
                Some(d) => {
                    let mut pass = 0u32;
                    for s in 0..NS {
                        let z = zc + dz[s];
                        if mask & 1 << s != 0 && (0.0..=1.0).contains(&z) && pipe.depth_compare.pass(z, unsafe { *d.add(at + s) }) {
                            pass |= 1 << s;
                        }
                    }
                    pass
                }
            };
            if pass == 0 {
                continue;
            }
            // Shaded at the centre, or where a covered sample is if the centre is outside.
            let mut vv = [f4::splat(0.0); MAX_VARYINGS];
            let iw = if !ms || (e[0] | e[1] | e[2]) >= 0 {
                let kx = f4::splat(kf);
                for j in 0..nv {
                    vv[j] = f4::madd(vrow[j], kx, pdx[j]);
                }
                iwrow + kf * iw_dx
            } else {
                let (ox, oy) = offs[mask.trailing_zeros() as usize];
                let (kx, ky) = (kf + ox as f32 / 16.0, oy as f32 / 16.0);
                let (kxv, kyv) = (f4::splat(kx), f4::splat(ky));
                for j in 0..nv {
                    vv[j] = f4::madd(f4::madd(vrow[j], kxv, pdx[j]), kyv, pdy[j]);
                }
                iwrow + kx * iw_dx + ky * iw_dy
            };
            let w = 1.0 / iw;
            let ww = f4::splat(w);
            let mut var = [[0.0f32; 4]; MAX_VARYINGS];
            for j in 0..nv {
                vv[j] = f4::mul(vv[j], ww);
                var[j] = f4::store(vv[j]);
            }
            let c = if S::DERIVATIVES {
                // (a / w)' = (a' - a w') / w, with a and w already divided here.
                let mut ddx = [[0.0f32; 4]; MAX_VARYINGS];
                let mut ddy = [[0.0f32; 4]; MAX_VARYINGS];
                let (sx, sy) = (f4::splat(-iw_dx), f4::splat(-iw_dy));
                for j in 0..nv {
                    ddx[j] = f4::store(f4::mul(f4::madd(pdx[j], vv[j], sx), ww));
                    ddy[j] = f4::store(f4::mul(f4::madd(pdy[j], vv[j], sy), ww));
                }
                shader.fragment_d(&var, &ddx, &ddy, tri.front)
            } else {
                shader.fragment(&var, tri.front)
            };
            if let Some(c) = c {
                // (Opaque screen colours: worked out once for all the samples.)
                let packed = (pipe.blend == Blend::Opaque && att.light.is_none() && !att.color.is_null()).then(|| blend(Blend::Opaque, c, 0, pipe.write_alpha));
                for s in 0..NS {
                    if pass & 1 << s != 0 {
                        match packed {
                            Some(v) => unsafe { *att.color.add(at + s) = v },
                            None => att.put(pipe, at + s, c),
                        }
                        if let (Some(d), true) = (depth, pipe.depth_write) {
                            unsafe { *d.add(at + s) = zc + dz[s] };
                        }
                    }
                }
            }
        }
    };
    let mut run = Run { var: [[0.0; 4]; MAX_VARYINGS], dx: &tri.vdx, dy: &tri.vdy, iw: 0.0, iw_dx, iw_dy, front: tri.front };
    let dzv = f4::load(&dz4, 0);
    let step = f4::splat(dzx);
    let stored = depth.filter(|_| pipe.depth_write);
    for y in y0..y1 {
        // Where on this row some sample can be inside, and where all of them are.
        let (lo, hi) = some.row(x0, x1, x0);
        if lo < hi {
            // The planes at this row's first pixel.
            let ry = (y - tri.bbox[1]) as f32;
            let zrow = tri.z[0] + ry as f64 * tri.z[2];
            let iwrow = tri.iw[0] + ry * iw_dy;
            let ryv = f4::splat(ry);
            let mut vrow = pv;
            for j in 0..nv {
                vrow[j] = f4::madd(pv[j], ryv, pdy[j]);
            }
            let (all_lo, all_hi) = if let Some(s) = &every { s.row(lo, hi, x0) } else { (lo, hi) };
            let line = y as usize * att.width;
            if by_runs && all_hi - all_lo >= 4 {
                // The pixels the edges cross one at a time; between them, where every sample
                // is inside, runs of up to 64 (each ending where the depth's 64 do): depth
                // tested four numbers at a time, coloured by the shader, written.
                if lo < all_lo {
                    scan(lo, all_lo, &row, zrow, iwrow, &vrow, line, all_lo, all_hi);
                }
                let mut x = all_lo;
                while x < all_hi {
                    let rel = x - x0;
                    let k0 = (rel & 63) as usize;
                    let n = ((all_hi - x) as usize).min(64 - k0);
                    let at0 = (line + x as usize) * NS;
                    let zb = f4::splat(depth_base(zrow, rel));
                    let whole: u64 = if n == 64 { !0 } else { (1u64 << n) - 1 };
                    let mut wanted = whole;
                    // Each pixel's depth at its centre, and which pass against what's there.
                    // SAFETY: zs has room for the last four; the run's samples are inside
                    // the depth attachment, whose last pixels are read one at a time.
                    unsafe {
                        match depth {
                            Some(d) if !ms => {
                                let dp = d.add(at0);
                                wanted = 0;
                                let mut i = 0;
                                while i < n {
                                    let k = (k0 + i) as f32;
                                    let z = f4::add(zb, f4::mul(f4::load(&[k, k + 1.0, k + 2.0, k + 3.0], 0), step));
                                    f4::store_ptr(zs.as_mut_ptr().add(i), z);
                                    if i + 4 <= n {
                                        wanted |= (passes(z, f4::load_ptr(dp.add(i))) as u64) << i;
                                    } else {
                                        for b in i..n {
                                            wanted |= ((passes(f4::splat(zs[b]), f4::splat(*dp.add(b))) & 1) as u64) << b;
                                        }
                                    }
                                    i += 4;
                                }
                            }
                            _ => {
                                let mut i = 0;
                                while i < n {
                                    let k = (k0 + i) as f32;
                                    f4::store_ptr(zs.as_mut_ptr().add(i), f4::add(zb, f4::mul(f4::load(&[k, k + 1.0, k + 2.0, k + 3.0], 0), step)));
                                    i += 4;
                                }
                                if let Some(d) = depth {
                                    let dp = d.add(at0);
                                    wanted = 0;
                                    for (k, p) in pass.iter_mut().enumerate().take(n) {
                                        let m = passes(f4::add(f4::splat(zs[k]), dzv), f4::load_ptr(dp.add(k * 4)));
                                        *p = m as u8;
                                        wanted |= ((m != 0) as u64) << k;
                                    }
                                } else if ms {
                                    pass[..n].fill(15);
                                }
                            }
                        }
                    }
                    if wanted != 0 {
                        let drawn = if att.color.is_null() {
                            wanted
                        } else {
                            let kx = f4::splat(rel as f32);
                            for j in 0..nv {
                                run.var[j] = f4::store(f4::madd(vrow[j], kx, pdx[j]));
                            }
                            run.iw = iwrow + rel as f32 * iw_dx;
                            shader.run(&run, wanted, &mut out[..(n + 3) & !3], pipe.write_alpha) & wanted
                        };
                        let dw = stored.map(|d| unsafe { d.add(at0) });
                        let cp = if att.color.is_null() { None } else { Some(unsafe { att.color.add(at0) }) };
                        // SAFETY: every write is to a sample of this run, in this band's rows.
                        unsafe {
                            if ms {
                                let mut left = drawn;
                                while left != 0 {
                                    let k = left.trailing_zeros() as usize;
                                    left &= left - 1;
                                    let m = pass[k] as u32;
                                    if m == 15 {
                                        if let Some(c) = cp {
                                            (c.add(k * 4) as *mut [u32; 4]).write_unaligned([out[k]; 4]);
                                        }
                                        if let Some(d) = dw {
                                            f4::store_ptr(d.add(k * 4), f4::add(f4::splat(zs[k]), dzv));
                                        }
                                    } else {
                                        for s in 0..4 {
                                            if m & 1 << s != 0 {
                                                if let Some(c) = cp {
                                                    *c.add(k * 4 + s) = out[k];
                                                }
                                                if let Some(d) = dw {
                                                    *d.add(k * 4 + s) = zs[k] + dz4[s];
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if drawn == whole {
                                // (Every pixel of the run: copied whole.)
                                if let Some(c) = cp {
                                    core::ptr::copy_nonoverlapping(out.as_ptr(), c, n);
                                }
                                if let Some(d) = dw {
                                    core::ptr::copy_nonoverlapping(zs.as_ptr(), d, n);
                                }
                            } else {
                                let mut left = drawn;
                                while left != 0 {
                                    let k = left.trailing_zeros() as usize;
                                    left &= left - 1;
                                    if let Some(c) = cp {
                                        *c.add(k) = out[k];
                                    }
                                    if let Some(d) = dw {
                                        *d.add(k) = zs[k];
                                    }
                                }
                            }
                        }
                    }
                    x += n as i32;
                }
                if all_hi < hi {
                    scan(all_hi, hi, &row, zrow, iwrow, &vrow, line, all_lo, all_hi);
                }
            } else {
                scan(lo, hi, &row, zrow, iwrow, &vrow, line, all_lo, all_hi);
            }
        }
        for k in 0..3 {
            row[k] += dx[k] * 16;
        }
        some.step();
        if let Some(s) = every.as_mut() {
            s.step();
        }
    }
}

// ---- lines and points ---------------------------------------------------------------------

/// Where lines and points are drawn (by the calling core alone).
struct Small {
    scissor: [i32; 4],
    att: Attach,
}

/// A clip-space vertex on the screen: x, y in pixels, depth, 1/w, and the varyings over w.
struct OnScreen {
    x: f32,
    y: f32,
    z: f32,
    iw: f32,
    var: Varyings,
}

fn on_screen(s: &Shaded, nv: usize, vp: &Viewport) -> Option<OnScreen> {
    let w = s.pos[3];
    if !(w > 0.0) {
        return None;
    }
    let iw = 1.0 / w;
    let mut var = [[0.0f32; 4]; MAX_VARYINGS];
    for j in 0..nv {
        for k in 0..4 {
            var[j][k] = s.var[j][k] * iw;
        }
    }
    Some(OnScreen {
        x: vp.x + (s.pos[0] * iw + 1.0) * 0.5 * vp.w,
        y: vp.y + (s.pos[1] * iw + 1.0) * 0.5 * vp.h,
        z: vp.min_depth + s.pos[2] * iw * (vp.max_depth - vp.min_depth),
        iw,
        var,
    })
}

/// One pixel of a line or point: depth test, fragment stage, blending.
#[allow(clippy::too_many_arguments)]
fn fragment_at<S: Shader>(px: i32, py: i32, z: f32, var: &Varyings, pipe: &Pipeline, shader: &S, out: &mut Small) {
    if px < out.scissor[0] || py < out.scissor[1] || px >= out.scissor[2] || py >= out.scissor[3] {
        return;
    }
    let ns = out.att.samples;
    let at = (py as usize * out.att.width + px as usize) * ns;
    let z = z + pipe.depth_bias;
    let depth = if pipe.depth_test { out.att.depth } else { None };
    // (Every sample of the pixel, at the line's depth.)
    let mut pass = 0u32;
    for s in 0..ns {
        if depth.is_none_or(|d| (0.0..=1.0).contains(&z) && pipe.depth_compare.pass(z, unsafe { *d.add(at + s) })) {
            pass |= 1 << s;
        }
    }
    if pass == 0 {
        return;
    }
    if let Some(c) = shader.fragment(var, true) {
        for s in 0..ns {
            if pass & 1 << s != 0 {
                out.att.put(pipe, at + s, c);
                if let (Some(d), true) = (depth, pipe.depth_write) {
                    unsafe { *d.add(at + s) = z };
                }
            }
        }
    }
}

/// A line: clipped to the view volume (as a parameter range along it), then a pixel per
/// column or row. True if any of it was left after clipping.
#[allow(clippy::too_many_arguments)]
fn line<S: Shader>(a: &Shaded, b: &Shaded, nv: usize, vp: &Viewport, pipe: &Pipeline, shader: &S, out: &mut Small) -> bool {
    let planes: [fn(&V4) -> f32; 6] = [|p| p[3] + p[0], |p| p[3] - p[0], |p| p[3] + p[1], |p| p[3] - p[1], |p| p[2], |p| p[3] - p[2]];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for plane in planes {
        let (da, db) = (plane(&a.pos), plane(&b.pos));
        if da < 0.0 && db < 0.0 {
            return false;
        }
        if da < 0.0 {
            t0 = t0.max(da / (da - db));
        } else if db < 0.0 {
            t1 = t1.min(da / (da - db));
        }
    }
    if t0 > t1 {
        return false;
    }
    let at = |t: f32| {
        let mut s = *a;
        for k in 0..4 {
            s.pos[k] = a.pos[k] + (b.pos[k] - a.pos[k]) * t;
        }
        for j in 0..nv {
            for k in 0..4 {
                s.var[j][k] = a.var[j][k] + (b.var[j][k] - a.var[j][k]) * t;
            }
        }
        s
    };
    let (Some(p), Some(q)) = (on_screen(&at(t0), nv, vp), on_screen(&at(t1), nv, vp)) else { return false };
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    if dx == 0.0 && dy == 0.0 {
        return true;
    }
    // Along the longer direction: the pixel centres from the start (included) to the end
    // (left out).
    let x_major = real::fabsf(dx) >= real::fabsf(dy);
    let (pa, pb, qa, qb) = if x_major { (p.x, q.x, p.y, q.y) } else { (p.y, q.y, p.x, q.x) };
    let (i0, i1) = if pb > pa { (real::ceilf(pa - 0.5) as i32, real::ceilf(pb - 0.5) as i32) } else { (real::floorf(pb - 0.5) as i32 + 1, real::floorf(pa - 0.5) as i32 + 1) };
    let width = (real::roundf(pipe.line_width) as i32).max(1);
    let limit = if x_major { (out.scissor[0] - 1, out.scissor[2] + 1) } else { (out.scissor[1] - 1, out.scissor[3] + 1) };
    for i in i0.max(limit.0)..i1.min(limit.1) {
        let t = (i as f32 + 0.5 - pa) / (pb - pa);
        let centre = real::floorf(qa + t * (qb - qa)) as i32;
        let z = p.z + t * (q.z - p.z);
        let iw = p.iw + t * (q.iw - p.iw);
        let mut var = [[0.0f32; 4]; MAX_VARYINGS];
        for j in 0..nv {
            for k in 0..4 {
                var[j][k] = (p.var[j][k] + t * (q.var[j][k] - p.var[j][k])) / iw;
            }
        }
        for w in 0..width {
            let j = centre - (width - 1) / 2 + w;
            let (px, py) = if x_major { (i, j) } else { (j, i) };
            fragment_at(px, py, z, &var, pipe, shader, out);
        }
    }
    true
}

/// A point: a square of `point_size` pixels round it, if it's inside the view volume.
fn point<S: Shader>(s: &Shaded, nv: usize, vp: &Viewport, pipe: &Pipeline, shader: &S, out: &mut Small) -> bool {
    let p = s.pos;
    if !(p[3] > 0.0) || p[0] < -p[3] || p[0] > p[3] || p[1] < -p[3] || p[1] > p[3] || p[2] < 0.0 || p[2] > p[3] {
        return false;
    }
    let Some(q) = on_screen(s, nv, vp) else { return false };
    let half = pipe.point_size.max(1.0) / 2.0;
    let mut var = [[0.0f32; 4]; MAX_VARYINGS];
    for j in 0..nv {
        for k in 0..4 {
            var[j][k] = q.var[j][k] / q.iw;
        }
    }
    let (x0, x1) = (real::ceilf(q.x - half - 0.5) as i32, real::ceilf(q.x + half - 0.5) as i32);
    let (y0, y1) = (real::ceilf(q.y - half - 0.5) as i32, real::ceilf(q.y + half - 0.5) as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            fragment_at(px, py, q.z, &var, pipe, shader, out);
        }
    }
    true
}

fn blend(mode: Blend, c: V4, old: u32, write_alpha: bool) -> u32 {
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let from = |shift: u32| ((old >> shift) & 255) as f32 / 255.0;
    let (r, g, b, top) = match mode {
        Blend::Opaque => (c[0], c[1], c[2], if write_alpha { to8(c[3]) } else { 255 }),
        Blend::Alpha => {
            let a = c[3].clamp(0.0, 1.0);
            let top = if write_alpha { old >> 24 } else { 255 };
            (c[0] * a + from(16) * (1.0 - a), c[1] * a + from(8) * (1.0 - a), c[2] * a + from(0) * (1.0 - a), top)
        }
        Blend::Add => (c[0] + from(16), c[1] + from(8), c[2] + from(0), if write_alpha { old >> 24 } else { 255 }),
    };
    top << 24 | to8(r) << 16 | to8(g) << 8 | to8(b)
}

/// The same for a floating-point attachment: nothing is clamped.
fn blend_light(mode: Blend, c: V4, old: &mut math::V3) {
    *old = match mode {
        Blend::Opaque => [c[0], c[1], c[2]],
        Blend::Alpha => {
            let a = c[3].clamp(0.0, 1.0);
            [c[0] * a + old[0] * (1.0 - a), c[1] * a + old[1] * (1.0 - a), c[2] * a + old[2] * (1.0 - a)]
        }
        Blend::Add => [c[0] + old[0], c[1] + old[1], c[2] + old[2]],
    };
}

// ---- multisampling's resolve -------------------------------------------------------------

/// Each pixel's samples made into one (vkCmdResolveImage), in linear light, as a resolve into
/// an sRGB image is: an edge half over a bright thing gets half its light, not the darker mix
/// that averaging the stored values gives. The top bytes are averaged as they are. Made once
/// (its tables), used for every picture.
pub struct Resolve {
    lin: [f32; 256],
    srgb: Vec<u8>,
}

const RESOLVE_STEPS: usize = 4096;

impl Resolve {
    pub fn new() -> Resolve {
        let lin = core::array::from_fn(|k| pbr::srgb_to_linear(k as f32 / 255.0));
        let srgb = (0..RESOLVE_STEPS).map(|i| (pbr::linear_to_srgb(i as f32 / (RESOLVE_STEPS - 1) as f32) * 255.0 + 0.5) as u8).collect();
        Resolve { lin, srgb }
    }

    /// One pixel from its samples (not all the same), the top bytes averaged as they are.
    #[inline(always)]
    pub fn mixed(&self, s: &[u32]) -> u32 {
        let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0u32);
        for &p in s {
            r += self.lin[((p >> 16) & 255) as usize];
            g += self.lin[((p >> 8) & 255) as usize];
            b += self.lin[(p & 255) as usize];
            a += p >> 24;
        }
        let k = (RESOLVE_STEPS - 1) as f32 / s.len() as f32;
        let q = |v: f32| self.srgb[((v * k + 0.5) as usize).min(RESOLVE_STEPS - 1)] as u32;
        (a / s.len() as u32) << 24 | q(r) << 16 | q(g) << 8 | q(b)
    }

    /// `src` (`w * h` pixels of `n` samples, a pixel's together) into `out` (`w * h`).
    pub fn pixels(&self, w: usize, h: usize, n: usize, src: &[u32], out: &mut [u32]) {
        if n <= 1 || src.len() < w * h * n || out.len() < w * h {
            let k = (w * h).min(src.len()).min(out.len());
            out[..k].copy_from_slice(&src[..k]);
            return;
        }
        let dst = Shared(out.as_mut_ptr());
        const ROWS: usize = 16;
        run(h.div_ceil(ROWS), &|part| {
            let dst = &dst;
            for i in part * ROWS * w..((part + 1) * ROWS).min(h) * w {
                let s = &src[i * n..i * n + n];
                // (Inside a triangle all four are the same.)
                let v = if s.iter().all(|&p| p == s[0]) { s[0] } else { self.mixed(s) };
                // SAFETY: each part writes only its own rows.
                unsafe { *dst.0.add(i) = v };
            }
        });
    }

    /// The same for light (a floating-point attachment): each pixel's samples averaged.
    pub fn light(w: usize, h: usize, n: usize, src: &[math::V3], out: &mut [math::V3]) {
        let n = n.max(1);
        for i in 0..(w * h).min(out.len()).min(src.len() / n) {
            let mut c = [0.0f32; 3];
            for p in &src[i * n..i * n + n] {
                c = [c[0] + p[0], c[1] + p[1], c[2] + p[2]];
            }
            out[i] = c.map(|v| v / n as f32);
        }
    }
}

impl Default for Resolve {
    fn default() -> Self {
        Self::new()
    }
}

// ---- a shader for lit, solid things ------------------------------------------------------

/// One light far away, a little light from everywhere, a highlight: the usual way to show
/// a solid thing. Varyings: 0 the normal, 1 the place (both in the world), 2 the texture
/// coordinates.
pub struct Lit<'a> {
    /// Model to clip space, model to world, and for normals the inverse transpose of the
    /// model's turning and stretching (the same as `model` when it only turns and resizes
    /// evenly).
    pub mvp: math::Mat4,
    pub model: math::Mat4,
    pub normals: math::Mat4,
    /// Towards the light, and where the eye is, in the world.
    pub light: math::V3,
    pub eye: math::V3,
    pub colour: math::V3,
    pub texture: Option<(&'a Texture, Sampler)>,
    /// The share of light that comes from everywhere (0 to 1).
    pub ambient: f32,
    /// How strong the highlight is (0: none).
    pub shine: f32,
}

impl Shader for Lit<'_> {
    type Vertex = mesh::Vertex;
    const VARYINGS: usize = 3;

    fn vertex(&self, v: &mesh::Vertex, out: &mut Varyings) -> V4 {
        let n = self.normals.direction(v.normal);
        let p = self.model.point(v.pos);
        out[0] = [n[0], n[1], n[2], 0.0];
        out[1] = [p[0], p[1], p[2], 1.0];
        out[2] = [v.uv[0], v.uv[1], 0.0, 0.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        let mut n = math::normalize([var[0][0], var[0][1], var[0][2]]);
        if !front {
            n = math::scale(n, -1.0);
        }
        let diffuse = math::dot(n, self.light).max(0.0);
        let mut c = self.colour;
        if let Some((t, s)) = self.texture {
            let x = t.sample(s, var[2][0], var[2][1]);
            c = [c[0] * x[0], c[1] * x[1], c[2] * x[2]];
        }
        let lit = self.ambient + (1.0 - self.ambient) * diffuse;
        let mut shine = 0.0;
        if self.shine > 0.0 && diffuse > 0.0 {
            // Blinn's highlight, the 32nd power by squaring.
            let view = math::normalize(math::sub(self.eye, [var[1][0], var[1][1], var[1][2]]));
            let h = math::normalize(math::add(view, self.light));
            let mut s = math::dot(n, h).max(0.0);
            for _ in 0..5 {
                s *= s;
            }
            shine = s * self.shine;
        }
        Some([c[0] * lit + shine, c[1] * lit + shine, c[2] * lit + shine, 1.0])
    }
}

// ---- the physically based shader ----------------------------------------------------------

/// The rasterizer's shader for `pbr` materials: the same surface model and the same sky as
/// the path tracer's, lit directly by the sun and by the dome (the dome's light gathered
/// roughly: `Sky::ambient` for the matt layer, the sky where a mirror would show it,
/// blurred by roughness, for the shine). With `shadows`, each pixel asks the scene's
/// acceleration structure whether the sun is hidden from it: a ray query from the fragment
/// stage (VK_KHR_ray_query), the way games mix the two ways of drawing. It gives light,
/// not screen colour: draw into a `Target` with `hdr` and develop that, or give it
/// `develop` to do so itself, pixel by pixel.
/// Varyings: 0 the normal, 1 the place (both in the world), 2 the texture coordinates.
pub struct Pbr<'a> {
    pub mvp: math::Mat4,
    pub model: math::Mat4,
    pub normals: math::Mat4,
    pub eye: math::V3,
    pub material: pbr::Material,
    pub sky: pbr::Sky,
    /// Multiplies the base colour; sampled by how fast it changes across the screen.
    pub texture: Option<(&'a Texture, Sampler)>,
    pub shadows: Option<&'a rt::Tlas>,
    pub develop: Option<&'a post::Develop>,
}

impl Shader for Pbr<'_> {
    type Vertex = mesh::Vertex;
    const VARYINGS: usize = 3;
    const DERIVATIVES: bool = true;

    fn vertex(&self, v: &mesh::Vertex, out: &mut Varyings) -> V4 {
        let n = self.normals.direction(v.normal);
        let p = self.model.point(v.pos);
        out[0] = [n[0], n[1], n[2], 0.0];
        out[1] = [p[0], p[1], p[2], 1.0];
        out[2] = [v.uv[0], v.uv[1], 0.0, 0.0];
        self.mvp.transform([v.pos[0], v.pos[1], v.pos[2], 1.0])
    }

    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        self.fragment_d(var, &[[0.0; 4]; MAX_VARYINGS], &[[0.0; 4]; MAX_VARYINGS], front)
    }

    fn fragment_d(&self, var: &Varyings, dx: &Varyings, dy: &Varyings, front: bool) -> Option<V4> {
        let mut n = math::normalize([var[0][0], var[0][1], var[0][2]]);
        if !front {
            n = math::scale(n, -1.0);
        }
        let p = [var[1][0], var[1][1], var[1][2]];
        let v = math::normalize(math::sub(self.eye, p));
        let mut m = self.material;
        if let Some((t, s)) = self.texture {
            let x = t.sample_grad(s, var[2][0], var[2][1], [dx[2][0], dx[2][1]], [dy[2][0], dy[2][1]]);
            m.base = pbr::mul(m.base, [pbr::srgb_to_linear(x[0]), pbr::srgb_to_linear(x[1]), pbr::srgb_to_linear(x[2])]);
        }
        let sky = &self.sky;
        let mut c = m.emission;
        // The sun, unless something stands between.
        let nl = math::dot(n, sky.sun);
        if nl > 0.0 {
            let hidden = self.shadows.is_some_and(|t| {
                let k = 1e-3 * (1.0 + p[0].abs().max(p[1].abs()).max(p[2].abs()));
                t.occluded(&rt::Ray { origin: math::add(p, math::scale(n, k)), dir: sky.sun, tmin: 0.0, tmax: f32::MAX }, 0xFF)
            });
            if !hidden {
                c = math::add(c, pbr::mul(pbr::mul(sky.sun_light, pbr::brdf(&m, n, v, sky.sun, true)), [nl; 3]));
            }
        }
        // The dome: on the matt layer from all over, on the shine from where a mirror
        // would show (towards the average as the surface gets rougher).
        let f = pbr::fresnel(m.f0(), math::dot(n, v).max(0.0));
        let all = sky.ambient(n);
        let seen = sky.dome(pbr::reflect(v, n));
        let r = m.roughness.clamp(0.0, 1.0);
        let matt = (1.0 - m.metallic) * (1.0 - m.transmission);
        for k in 0..3 {
            let shine = seen[k] + (all[k] - seen[k]) * r;
            c[k] += (1.0 - f[k]) * m.base[k] * matt * all[k] + f[k] * shine * (1.0 - 0.5 * r);
        }
        Some(match self.develop {
            Some(d) => {
                let px = d.pixel(c);
                [((px >> 16) & 255) as f32 / 255.0, ((px >> 8) & 255) as f32 / 255.0, (px & 255) as f32 / 255.0, 1.0]
            }
            None => [c[0], c[1], c[2], 1.0],
        })
    }
}
