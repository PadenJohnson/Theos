//! A whole scene for the 3D pipeline of Intel's Ivy Bridge graphics chip, as the commands and
//! states the chip takes: many draws in one job, every one with the same small pixel program.
//!
//! The program is the X driver's own for a picture times a coloured mask, right in
//! perspective (xf86-video-intel's "component alpha" kernel, as assembled there for this
//! chip): `colour = picture(s, t) x light(u, v)`, all four channels. With it Theos draws
//!
//! - a solid thing: its picture (or white) times a light picture's row, which holds the
//!   thing's colour from dark to full, so the light worked out at each corner picks the
//!   brightness (and the row's opacity is the lamp's share of that light);
//! - its highlights: white times a row from black to white, added where the same surface is;
//! - see-through things and labels: the same, laid over by their opacity;
//! - shadows on a table: black laid over by the shadow's darkness, each pixel once (the
//!   chip's stencil buffer holds the number of the shadow that last fell there).
//!
//! Nothing here touches the chip: `scene` only writes words, and `intel3dplay` carries the
//! same words out on the processor, which is how this is checked without the chip
//! (tools/chiptest) and how QEMU tries the whole path ("fakeengines"). `intelrender` gives
//! the words to the render engine.

use alloc::vec::Vec;

// The pixel shader programs: machine code for the chip's execution units, as assembled for
// Ivy Bridge in xf86-video-intel (src/render_program/exa_wm_*.g7b, and exa_wm_noca.g6b and
// exa_wm_ca.g6b):
//
// Copyright © 2010 Intel Corporation
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify, merge,
// publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
// to whom the Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice (including the next paragraph) shall
// be included in all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
// INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
// PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
// FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
// OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.
//
// Each piece does one step: where in the picture a pixel looks (plain, or divided through
// for perspective), fetching the colour there, the same for a second picture ("mask"),
// multiplying the colour by the mask's opacity or by its colour, writing the result.
#[rustfmt::skip]
pub mod kernels {
    pub const SRC_AFFINE: [[u32; 4]; 4] = [
        [0x0060005a, 0x284077bd, 0x000000c0, 0x008d0040],
        [0x0060005a, 0x286077bd, 0x000000c0, 0x008d0080],
        [0x0060005a, 0x288077bd, 0x000000d0, 0x008d0040],
        [0x0060005a, 0x28a077bd, 0x000000d0, 0x008d0080],
    ];
    pub const SRC_PROJECTIVE: [[u32; 4]; 12] = [
        [0x0060005a, 0x23c077bd, 0x000000e0, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x000000e0, 0x008d0080],
        [0x01600038, 0x218003bd, 0x008d03c0, 0x00000000],
        [0x01600038, 0x21a003bd, 0x008d03e0, 0x00000000],
        [0x0060005a, 0x23c077bd, 0x000000c0, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x000000c0, 0x008d0080],
        [0x00600041, 0x284077bd, 0x008d03c0, 0x008d0180],
        [0x00600041, 0x286077bd, 0x008d03e0, 0x008d01a0],
        [0x0060005a, 0x23c077bd, 0x000000d0, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x000000d0, 0x008d0080],
        [0x00600041, 0x288077bd, 0x008d03c0, 0x008d0180],
        [0x00600041, 0x28a077bd, 0x008d03e0, 0x008d01a0],
    ];
    pub const SRC_SAMPLE_ARGB: [[u32; 4]; 3] = [
        [0x00000201, 0x20080061, 0x00000000, 0x00000000],
        [0x00600001, 0x28200021, 0x008d0000, 0x00000000],
        [0x02800031, 0x21c01ca9, 0x00000820, 0x0a8c0001],
    ];
    pub const MASK_AFFINE: [[u32; 4]; 4] = [
        [0x0060005a, 0x290077bd, 0x00000100, 0x008d0040],
        [0x0060005a, 0x292077bd, 0x00000100, 0x008d0080],
        [0x0060005a, 0x294077bd, 0x00000110, 0x008d0040],
        [0x0060005a, 0x296077bd, 0x00000110, 0x008d0080],
    ];
    pub const MASK_PROJECTIVE: [[u32; 4]; 12] = [
        [0x0060005a, 0x23c077bd, 0x00000120, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x00000120, 0x008d0080],
        [0x01600038, 0x218003bd, 0x008d03c0, 0x00000000],
        [0x01600038, 0x21a003bd, 0x008d03e0, 0x00000000],
        [0x0060005a, 0x23c077bd, 0x00000100, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x00000100, 0x008d0080],
        [0x00600041, 0x290077bd, 0x008d03c0, 0x008d0180],
        [0x00600041, 0x292077bd, 0x008d03e0, 0x008d01a0],
        [0x0060005a, 0x23c077bd, 0x00000110, 0x008d0040],
        [0x0060005a, 0x23e077bd, 0x00000110, 0x008d0080],
        [0x00600041, 0x294077bd, 0x008d03c0, 0x008d0180],
        [0x00600041, 0x296077bd, 0x008d03e0, 0x008d01a0],
    ];
    pub const MASK_SAMPLE_A: [[u32; 4]; 3] = [
        [0x00000201, 0x20080061, 0x00000000, 0x00007000],
        [0x00600001, 0x28e00021, 0x008d0000, 0x00000000],
        [0x02800031, 0x23801ca9, 0x000008e0, 0x0a2c0102],
    ];
    pub const MASK_SAMPLE_ARGB: [[u32; 4]; 3] = [
        [0x00000201, 0x20080061, 0x00000000, 0x00000000],
        [0x00600001, 0x28e00021, 0x008d0000, 0x00000000],
        [0x02800031, 0x22c01ca9, 0x000008e0, 0x0a8c0102],
    ];
    pub const NOCA: [[u32; 4]; 4] = [
        [0x00800041, 0x21c077bd, 0x008d01c0, 0x008d0380],
        [0x00800041, 0x220077bd, 0x008d0200, 0x008d0380],
        [0x00800041, 0x224077bd, 0x008d0240, 0x008d0380],
        [0x00800041, 0x228077bd, 0x008d0280, 0x008d0380],
    ];
    pub const CA: [[u32; 4]; 4] = [
        [0x00800041, 0x21c077bd, 0x008d01c0, 0x008d02c0],
        [0x00800041, 0x220077bd, 0x008d0200, 0x008d0300],
        [0x00800041, 0x224077bd, 0x008d0240, 0x008d0340],
        [0x00800041, 0x228077bd, 0x008d0280, 0x008d0380],
    ];
    pub const WRITE: [[u32; 4]; 17] = [
        [0x00600001, 0x284003bd, 0x008d01c0, 0x00000000],
        [0x00600001, 0x286003bd, 0x008d01e0, 0x00000000],
        [0x00600001, 0x288003bd, 0x008d0200, 0x00000000],
        [0x00600001, 0x28a003bd, 0x008d0220, 0x00000000],
        [0x00600001, 0x28c003bd, 0x008d0240, 0x00000000],
        [0x00600001, 0x28e003bd, 0x008d0260, 0x00000000],
        [0x00600001, 0x290003bd, 0x008d0280, 0x00000000],
        [0x00600001, 0x292003bd, 0x008d02a0, 0x00000000],
        [0x05800031, 0x24001ca8, 0x00000840, 0x90031000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
        [0x0000007e, 0x00000000, 0x00000000, 0x00000000],
    ];

    /// A scene's program: a picture times a coloured mask, both right in perspective (the X
    /// driver's `ps_kernel_maskca_projective` for this chip).
    pub const SCENE: [&[[u32; 4]]; 6] = [&SRC_PROJECTIVE, &SRC_SAMPLE_ARGB, &MASK_PROJECTIVE, &MASK_SAMPLE_ARGB, &CA, &WRITE];
}

/// The scene's program as words (to be put at a 64-byte boundary in the engines' memory).
#[allow(dead_code)]
pub fn program() -> Vec<u32> {
    kernels::SCENE.iter().flat_map(|piece| piece.iter().flatten().copied()).collect()
}

pub const fn op(pipeline: u32, opcode: u32, sub: u32) -> u32 {
    3 << 29 | pipeline << 27 | opcode << 24 | sub << 16
}
pub const PIPELINE_SELECT: u32 = op(1, 1, 4);
pub const STATE_BASE_ADDRESS: u32 = op(0, 1, 1);
pub const STATE_SIP: u32 = op(0, 1, 2);
pub const PIPE_CONTROL: u32 = op(3, 2, 0);
pub const VERTEX_BUFFERS: u32 = op(3, 0, 8);
pub const INDEX_BUFFER: u32 = op(3, 0, 0x0A);
pub const VERTEX_ELEMENTS: u32 = op(3, 0, 9);
pub const DRAWING_RECTANGLE: u32 = op(3, 1, 0);
pub const PRIMITIVE: u32 = op(3, 3, 0);
pub const MULTISAMPLE: u32 = op(3, 1, 0x0D);
pub const SAMPLE_MASK: u32 = op(3, 0, 0x18);
pub const CC_STATE_POINTERS: u32 = op(3, 0, 0x0E);
pub const VS: u32 = op(3, 0, 0x10);
pub const GS: u32 = op(3, 0, 0x11);
pub const CLIP: u32 = op(3, 0, 0x12);
pub const SF: u32 = op(3, 0, 0x13);
pub const WM: u32 = op(3, 0, 0x14);
pub const CONSTANT_VS: u32 = op(3, 0, 0x15);
pub const CONSTANT_GS: u32 = op(3, 0, 0x16);
pub const CONSTANT_PS: u32 = op(3, 0, 0x17);
pub const CLEAR_PARAMS: u32 = op(3, 0, 0x04);
pub const DEPTH_BUFFER: u32 = op(3, 0, 0x05);
pub const STENCIL_BUFFER: u32 = op(3, 0, 0x06);
pub const HIER_DEPTH_BUFFER: u32 = op(3, 0, 0x07);
pub const CONSTANT_HS: u32 = op(3, 0, 0x19);
pub const CONSTANT_DS: u32 = op(3, 0, 0x1A);
pub const HS: u32 = op(3, 0, 0x1B);
pub const TE: u32 = op(3, 0, 0x1C);
pub const DS: u32 = op(3, 0, 0x1D);
pub const STREAMOUT: u32 = op(3, 0, 0x1E);
pub const SBE: u32 = op(3, 0, 0x1F);
pub const PS: u32 = op(3, 0, 0x20);
pub const VIEWPORT_POINTERS_SF_CL: u32 = op(3, 0, 0x21);
pub const VIEWPORT_POINTERS_CC: u32 = op(3, 0, 0x23);
pub const BLEND_STATE_POINTERS: u32 = op(3, 0, 0x24);
pub const DEPTH_STENCIL_STATE_POINTERS: u32 = op(3, 0, 0x25);
pub const BINDING_TABLE_POINTERS_HS: u32 = op(3, 0, 0x27);
pub const BINDING_TABLE_POINTERS_DS: u32 = op(3, 0, 0x28);
pub const BINDING_TABLE_POINTERS_GS: u32 = op(3, 0, 0x29);
pub const BINDING_TABLE_POINTERS_PS: u32 = op(3, 0, 0x2A);
pub const SAMPLER_STATE_POINTERS_PS: u32 = op(3, 0, 0x2F);
pub const URB_VS: u32 = op(3, 0, 0x30);
pub const URB_HS: u32 = op(3, 0, 0x31);
pub const URB_DS: u32 = op(3, 0, 0x32);
pub const URB_GS: u32 = op(3, 0, 0x33);
pub const PUSH_CONSTANT_ALLOC_PS: u32 = op(3, 1, 0x16);
pub const MI_BATCH_BUFFER_END: u32 = 0x0A << 23;
pub const MI_NOOP: u32 = 0;

pub const R32G32_FLOAT: u32 = 0x085;
pub const R32G32B32_FLOAT: u32 = 0x040;

/// Pixel formats (the chip's surface format numbers).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    /// 0xAARRGGBB with the opacity used.
    Bgra = 0x0C0,
    /// 0x00RRGGBB (opaque).
    Bgrx = 0x0E9,
    /// One byte of opacity a pixel.
    A8 = 0x144,
}

/// A picture in the engines' memory: where, its size and bytes a row.
#[derive(Clone, Copy, Debug)]
pub struct Surf {
    pub gtt: u32,
    pub w: u32,
    pub h: u32,
    pub pitch: u32,
    pub format: Format,
}

impl Surf {
    /// The chip's state for it (render target or picture): 8 words.
    pub fn state(&self) -> [u32; 8] {
        [1 << 29 | (self.format as u32) << 18, self.gtt, (self.h - 1) << 16 | (self.w - 1), self.pitch - 1, 0, 0, 0, 0]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Nearest,
    Linear,
    /// Bilinear, the picture repeating beyond its edges.
    LinearRepeat,
}

impl Filter {
    /// The chip's sampler state for it (4 words), its border colour at `border`.
    pub fn sampler(self, border: u32) -> [u32; 4] {
        let (f, wrap) = match self {
            Filter::Nearest => (0, 2),
            Filter::Linear => (1, 2),
            Filter::LinearRepeat => (1, 0),
        };
        [1 << 29 | 1 << 28 | f << 17 | f << 14, 0, border, wrap << 6 | wrap << 3 | wrap]
    }
}

// Blend factors and what the tests compare by (the chip's numbers).
pub const ONE: u32 = 1;
pub const SRC_ALPHA: u32 = 3;
pub const ZERO: u32 = 0x11;
pub const INV_SRC_ALPHA: u32 = 0x13;
pub const ALWAYS: u32 = 0;
pub const LESS: u32 = 2;
pub const EQUAL: u32 = 3;
pub const LEQUAL: u32 = 4;
pub const GREATER: u32 = 5;
pub const NOTEQUAL: u32 = 6;
/// What a stencil test leaves: as it was, or the number it was tested against.
pub const KEEP: u32 = 0;
pub const REPLACE: u32 = 2;

/// How a draw's colours meet what's there. The top byte (opacity) of what's there is only
/// written by `Copy` (a solid thing's is the lamp's share of its light) and `Shade`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    /// They replace it.
    Copy,
    /// Laid over by their opacity.
    Over,
    /// Added.
    Add,
    /// Added by their opacity.
    AddOver,
    /// Laid over by their opacity, and the top byte becomes 0 (a shadow: the lamp's light
    /// is gone there).
    Shade,
}

impl Mix {
    /// The chip's blend state's first word: colours by (source, destination) factors, the
    /// top byte by its own.
    pub fn word(self) -> u32 {
        let on = |src: u32, dst: u32, asrc: u32, adst: u32| 1 << 31 | 1 << 30 | asrc << 20 | adst << 15 | src << 5 | dst;
        match self {
            Mix::Copy => 0,
            Mix::Over => on(SRC_ALPHA, INV_SRC_ALPHA, ZERO, ONE),
            Mix::Add => on(ONE, ONE, ZERO, ONE),
            Mix::AddOver => on(SRC_ALPHA, ONE, ZERO, ONE),
            Mix::Shade => on(SRC_ALPHA, INV_SRC_ALPHA, ZERO, ZERO),
        }
    }
}

/// How a draw uses the depth buffer. A place as near as what's there counts as seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// Seen where nothing nearer is, and remembered (a solid thing).
    Solid,
    /// Seen where nothing nearer is, nothing remembered (see-through things, labels).
    Seen,
    /// Seen only where it's nearer than what's there, nothing remembered (shadows on a table).
    Nearer,
    /// Only where exactly what's there is (a second pass over the same triangles).
    Same,
}

impl Depth {
    /// The third word of the chip's depth and stencil state.
    pub fn word(self) -> u32 {
        match self {
            Depth::Solid => 1 << 31 | LEQUAL << 27 | 1 << 26,
            Depth::Seen => 1 << 31 | LEQUAL << 27,
            Depth::Nearer => 1 << 31 | LESS << 27,
            Depth::Same => 1 << 31 | EQUAL << 27,
        }
    }
}

/// Floats a corner: its place x, y (pixels) and z (0 near to 1 far); the picture's
/// coordinates times q, and q (one over the corner's distance); the light picture's, times q,
/// and q; the highlight's place in the light picture, times q, and q.
pub const CORNER: usize = 12;

/// No picture: white.
pub const WHITE: u32 = u32::MAX;

/// One draw: triangles of one look.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    /// Which of the scene's pictures (`WHITE`: none).
    pub picture: u32,
    pub filter: Filter,
    pub mix: Mix,
    pub depth: Depth,
    /// Nothing is drawn (or remembered) where the result's opacity is under 2 of 255: a
    /// solid thing whose picture has holes.
    pub cutout: bool,
    /// 0, or a shadow's number: drawn only where the mark isn't this number already, and
    /// the mark becomes it (so a pixel under several of the shadow's triangles darkens once).
    pub mark: u8,
    /// The highlights' pass: white, and the corner's last three numbers for the light.
    pub highlight: bool,
    /// Its triangles: `count` corner numbers from the `first`, each added to `base`.
    pub first: u32,
    pub count: u32,
    pub base: u32,
}

/// The depth buffer (32-bit floats in the chip's tiled layout) and, if the scene has
/// shadows, the marks (a byte a pixel, in the chip's own layout; never read by the
/// processor): where, and bytes a row.
#[derive(Clone, Copy, Debug)]
pub struct Buffers {
    pub depth: u32,
    pub depth_pitch: u32,
    pub marks: Option<(u32, u32)>,
}

/// Bytes a row of a depth buffer `w` wide, and its rows (whole tiles: 128 bytes by 32 rows).
pub fn depth_layout(w: u32, h: u32) -> (u32, u32) {
    ((w * 4).next_multiple_of(128), h.next_multiple_of(32))
}

/// Bytes a row of the marks for a picture `w` wide, and the rows to have memory for (whole
/// tiles of 64 by 64, and as much again: the chip keeps two rows side by side).
pub fn marks_layout(w: u32, h: u32) -> (u32, u32) {
    (w.next_multiple_of(128), h.next_multiple_of(64) * 2)
}

/// Where the job's own memory is: its states (also the base surfaces are counted from), the
/// program, the corners and the corner numbers (with their lengths in bytes).
#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub state: u32,
    pub program: u32,
    pub corners: u32,
    pub corner_bytes: u32,
    pub indices: u32,
    pub index_bytes: u32,
}

/// The most words `scene`'s states and commands take.
pub fn state_words(parts: usize, pictures: usize) -> usize {
    16 * (parts + 2 * pictures + 41)
}
pub fn batch_words(parts: usize) -> usize {
    200 + parts * 40
}

/// State objects written one after another, each at a 64-byte boundary; the same one isn't
/// written twice. The binding tables have the start to themselves: the chip is told where
/// one is in 16 bits, counted from the surfaces' base, so they must lie in its first 64 KiB.
struct States {
    words: Vec<u32>,
    base: u32,
    made: Vec<(Vec<u32>, u32)>,
    tables: Vec<[u32; 3]>,
}

impl States {
    /// Where `words` are (an address for the chip).
    fn put(&mut self, words: &[u32]) -> u32 {
        if let Some((_, at)) = self.made.iter().find(|(w, _)| w == words) {
            return *at;
        }
        let at = self.words.len().next_multiple_of(16);
        self.words.resize(at, 0);
        self.words.extend_from_slice(words);
        let at = self.base + at as u32 * 4;
        self.made.push((words.to_vec(), at));
        at
    }

    /// Where the binding table with these three entries is, counted from the base. (There
    /// is room for one for each picture and one for white, which is all there can be.)
    fn table(&mut self, entries: [u32; 3]) -> u32 {
        let k = match self.tables.iter().position(|t| *t == entries) {
            Some(k) => k,
            None => {
                self.tables.push(entries);
                self.tables.len() - 1
            }
        };
        self.words[k * 16..k * 16 + 3].copy_from_slice(&entries);
        k as u32 * 64
    }
}

/// A scene as one job: `parts` drawn in order into `to` with `buffers`, their pictures from
/// `pictures`, the light from `light` (looked up bilinear, clamped) and plain white from
/// `white`. Answers the states (to be put at `at.state`) and the commands.
pub fn scene(to: &Surf, buffers: &Buffers, light: &Surf, white: &Surf, pictures: &[Surf], parts: &[Part], at: &Places) -> (Vec<u32>, Vec<u32>) {
    let mut st = States { words: Vec::with_capacity(state_words(parts.len(), pictures.len())), base: at.state, made: Vec::new(), tables: Vec::new() };
    st.words.resize((pictures.len() + 1) * 16, 0);
    let mut c: Vec<u32> = Vec::with_capacity(batch_words(parts.len()));
    let border = st.put(&[0; 16]);
    let viewport = st.put(&[0.0f32.to_bits(), 1.0f32.to_bits()]);
    let (dst, light_at, white_at) = (st.put(&to.state()) - at.state, st.put(&light.state()) - at.state, st.put(&white.state()) - at.state);
    // What never changes: the 3D pipeline, one sample a pixel.
    c.extend_from_slice(&[PIPE_CONTROL | (4 - 2), 1 << 12 | 1 << 11 | 1, 0, 0]);
    c.push(PIPELINE_SELECT);
    c.extend_from_slice(&[MULTISAMPLE | (4 - 2), 0, 0, 0]);
    c.extend_from_slice(&[SAMPLE_MASK, 1]);
    c.extend_from_slice(&[STATE_SIP, 0]);
    // Where states are: addresses as they are, but for the surfaces (from the states').
    c.extend_from_slice(&[STATE_BASE_ADDRESS | (10 - 2), 1, at.state | 1, 1, 1, 1, 1, 1, 1, 1]);
    c.extend_from_slice(&[VIEWPORT_POINTERS_CC, viewport, VIEWPORT_POINTERS_SF_CL, 0]);
    // The buffer between the stages: 8 KiB of constants for the pixel shader (unused), then
    // 32 entries for corners.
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
    // The depth buffer (32-bit float) and, if there are any, the marks (the stencil buffer,
    // whose row length is given doubled): both may be written; each draw's state says
    // whether it does.
    let (marks_on, marks) = match buffers.marks {
        Some((at, pitch)) => (1 << 27, [2 * pitch - 1, at]),
        None => (0, [0, 0]),
    };
    c.extend_from_slice(&[DEPTH_BUFFER | (7 - 2), 1 << 29 | 1 << 28 | marks_on | 1 << 18 | (buffers.depth_pitch - 1), buffers.depth, (to.h - 1) << 18 | (to.w - 1) << 4, 0, 0, 0]);
    c.extend_from_slice(&[STENCIL_BUFFER | (3 - 2), marks[0], marks[1]]);
    c.extend_from_slice(&[HIER_DEPTH_BUFFER | (3 - 2), 0, 0]);
    c.extend_from_slice(&[CLEAR_PARAMS | (3 - 2), 0, 0]);
    // No constants; no vertex shader (the corners pass as they are); no clipping.
    c.extend_from_slice(&[CONSTANT_PS | (7 - 2), 0, 0, 0, 0, 0, 0]);
    c.extend_from_slice(&[CONSTANT_VS | (7 - 2), 0, 0, 0, 0, 0, 0]);
    c.extend_from_slice(&[VS | (6 - 2), 0, 0, 0, 0, 0]);
    c.extend_from_slice(&[CLIP | (4 - 2), 0, 0, 0]);
    // What the pixel shader is handed from each corner: two sets of coordinates, read after
    // the corner's header and position. Both faces of a triangle are drawn.
    c.extend_from_slice(&[SBE | (14 - 2), 2 << 22 | 1 << 11 | 1 << 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    c.extend_from_slice(&[SF | (7 - 2), 1 << 12, 1 << 29, 2 << 25, 0, 0, 0]);
    c.extend_from_slice(&[DRAWING_RECTANGLE | (4 - 2), 0, (to.h - 1) << 16 | (to.w - 1), 0]);
    c.extend_from_slice(&[VERTEX_BUFFERS | (5 - 2), 1 << 14 | CORNER as u32 * 4, at.corners, at.corners + at.corner_bytes.max(4) - 1, 0]);
    // (32-bit corner numbers.)
    c.extend_from_slice(&[INDEX_BUFFER | 2 << 8 | (3 - 2), at.indices, at.indices + at.index_bytes.max(4) - 1]);
    let light_sampler = Filter::Linear.sampler(border);
    for p in parts {
        // The binding table (where to draw, the picture, the light), the samplers.
        let src = match pictures.get(p.picture as usize) {
            Some(s) if !p.highlight => st.put(&s.state()) - at.state,
            _ => white_at,
        };
        let table = st.table([dst, src, light_at]);
        let s0 = (if p.highlight { Filter::Nearest } else { p.filter }).sampler(border);
        let samplers = st.put(&[s0[0], s0[1], s0[2], s0[3], light_sampler[0], light_sampler[1], light_sampler[2], light_sampler[3]]);
        // Blending and the opacity test; the mark's number; depth and the marks' test.
        let blend = st.put(&[p.mix.word(), 3 | if p.cutout { 1 << 16 | GREATER << 13 } else { 0 }]);
        let cc = st.put(&[(p.mark as u32) << 24, 1, 1.0f32.to_bits(), 0.0f32.to_bits(), 1.0f32.to_bits(), 1.0f32.to_bits()]);
        let ds = st.put(&[if p.mark != 0 { 1 << 31 | NOTEQUAL << 28 | KEEP << 25 | KEEP << 22 | REPLACE << 19 | 1 << 18 } else { 0 }, 0xFF << 24 | 0xFF << 16, p.depth.word()]);
        c.extend_from_slice(&[BLEND_STATE_POINTERS, blend | 1, CC_STATE_POINTERS, cc | 1, DEPTH_STENCIL_STATE_POINTERS, ds | 1]);
        c.extend_from_slice(&[SAMPLER_STATE_POINTERS_PS, samplers]);
        // The pixel shader: pixels may be dropped by it (the opacity test) or not.
        c.extend_from_slice(&[WM | (3 - 2), 1 << 29 | 1 << 11 | if p.cutout { 1 << 25 } else { 0 }, 0]);
        c.extend_from_slice(&[PS | (8 - 2), at.program, 1 << 27 | 3 << 18, 0, (48 - 1) << 24 | 1 << 10 | 1 << 1, 6 << 16, 0, 0]);
        c.extend_from_slice(&[BINDING_TABLE_POINTERS_PS, table]);
        // A corner in the buffer: before everything a header of zeros; its place (x, y, z,
        // and 1); the picture's coordinates; the light's, or for highlights the last three.
        let (zeros, three) = (2u32 << 28 | 2 << 24 | 2 << 20 | 2 << 16, 1u32 << 28 | 1 << 24 | 1 << 20 | 3 << 16);
        let valid = 1u32 << 25;
        c.push(VERTEX_ELEMENTS | (2 * 4 + 1 - 2));
        c.extend_from_slice(&[valid | R32G32_FLOAT << 16, zeros]);
        c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16, three]);
        c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16 | 12, three]);
        c.extend_from_slice(&[valid | R32G32B32_FLOAT << 16 | if p.highlight { 36 } else { 24 }, three]);
        c.extend_from_slice(&[PRIMITIVE | (7 - 2), 1 << 8 | 0x04, p.count, p.first, 1, 0, p.base]);
    }
    c.push(MI_BATCH_BUFFER_END);
    if c.len() % 2 != 0 {
        c.push(MI_NOOP);
    }
    (st.words, c)
}

// ---- a job as the 3D stage gives it ---------------------------------------------------------

/// A job's parts as the 3D stage describes them (`g3d::chip`: eight words each), checked
/// and made into draws; `Err` says what's wrong with them. Nothing an app sends gets to the
/// chip unlooked at: every corner number must be one of the job's `corners`, every picture
/// one the app gave (`picture` answers its place among the scene's pictures). A part that
/// says "everything so far is behind what comes next" ends a list: the depths are set far
/// between one list and the next.
/// `can`: what the chip does here (`g3d::chip::can`'s bits): a part with a hole test or a
/// shadow's number is refused where it doesn't do those.
pub fn parts(words: &[u32], corners: usize, indices: &[u32], can: u32, picture: &mut dyn FnMut(u32) -> Option<u32>) -> Result<Vec<Vec<Part>>, &'static str> {
    use crate::g3d::chip::{how, PART};
    if words.len() % PART != 0 {
        return Err("parts not whole");
    }
    let mut lists = alloc::vec![Vec::new()];
    for w in words.chunks_exact(PART) {
        let h = w[1];
        if h & how::BEHIND != 0 {
            lists.push(Vec::new());
            continue;
        }
        if h & !(how::LINEAR | how::REPEAT | how::MIX | how::DEPTH | how::CUTOUT | how::HIGHLIGHT) != 0 || w[6] != 0 || w[7] != 0 {
            return Err("a part says something unknown");
        }
        let mix = match h & how::MIX {
            how::COPY => Mix::Copy,
            how::OVER => Mix::Over,
            how::ADD => Mix::Add,
            how::ADD_OVER => Mix::AddOver,
            how::SHADE => Mix::Shade,
            _ => return Err("a part mixes in an unknown way"),
        };
        let depth = match h & how::DEPTH {
            how::SOLID => Depth::Solid,
            how::SEEN => Depth::Seen,
            how::NEARER => Depth::Nearer,
            how::SAME => Depth::Same,
            _ => return Err("a part uses depth in an unknown way"),
        };
        let filter = match (h & how::LINEAR != 0, h & how::REPEAT != 0) {
            (false, _) => Filter::Nearest,
            (true, false) => Filter::Linear,
            (true, true) => Filter::LinearRepeat,
        };
        if w[2] > 255 {
            return Err("a shadow's number over 255");
        }
        if (w[2] != 0 && can & crate::g3d::chip::can::MARKS == 0) || (h & how::CUTOUT != 0 && can & crate::g3d::chip::can::HOLES == 0) {
            return Err("a part asks what the chip doesn't do here");
        }
        let (first, count, base) = (w[3] as usize, w[4] as usize, w[5] as usize);
        if count % 3 != 0 || first.checked_add(count).is_none_or(|end| end > indices.len()) {
            return Err("a part's corner numbers aren't all there");
        }
        let most = indices[first..first + count].iter().copied().max().unwrap_or(0) as usize;
        if count > 0 && base.checked_add(most).is_none_or(|c| c >= corners) {
            return Err("a part names a corner that isn't there");
        }
        let picture = match w[0] {
            0 => WHITE,
            id => picture(id).ok_or("a part shows a picture that wasn't given")?,
        };
        if count > 0 {
            lists.last_mut().unwrap().push(Part { picture, filter, mix, depth, cutout: h & how::CUTOUT != 0, mark: w[2] as u8, highlight: h & how::HIGHLIGHT != 0, first: w[3], count: w[4], base: w[5] });
        }
    }
    Ok(lists)
}

/// A corner's place made safe for the chip: on its sheet, and a number (an app may send
/// anything). The other nine of a corner's floats are picture coordinates, which the chip
/// takes whatever they are.
#[inline(always)]
pub fn safe_place(x: f32, y: f32, z: f32) -> [f32; 3] {
    let on = |v: f32| if v.is_finite() { v.clamp(-8192.0, 16000.0) } else { 0.0 };
    [on(x), on(y), if z.is_finite() { z.clamp(0.0, 1.0) } else { 0.0 }]
}

// ---- the depth buffer's layout ------------------------------------------------------------

/// Where a 16-byte piece of a row is in tiled memory: its tile (32 rows of 128 bytes), its
/// column in the tile (512 bytes each), its row (16 bytes each); `swizzled`: bit 9 mixed
/// into bit 6 (as the chip's registers may ask).
#[inline(always)]
pub fn tiled(x_bytes: usize, row: usize, pitch: usize, swizzled: bool) -> usize {
    let o = ((row / 32) * (pitch / 128) + x_bytes / 128) * 4096 + ((x_bytes % 128) / 16) * 512 + (row % 32) * 16;
    if swizzled { o ^ ((o >> 3) & 64) } else { o }
}

/// Rows of 32-bit numbers (`w` a row) put into the tiled layout.
pub fn to_tiles(rows: &[u32], w: usize, h: usize, tiles: &mut [u32], pitch: usize, swizzled: bool) {
    for y in 0..h.min(rows.len() / w.max(1)) {
        let row = &rows[y * w..y * w + w];
        for x in (0..w).step_by(4) {
            let o = tiled(x * 4, y, pitch, swizzled) / 4;
            let n = (w - x).min(4);
            if let Some(t) = tiles.get_mut(o..o + n) {
                t.copy_from_slice(&row[x..x + n]);
            }
        }
    }
}

/// And taken out of it again.
pub fn from_tiles(tiles: &[u32], pitch: usize, swizzled: bool, rows: &mut [u32], w: usize, h: usize) {
    for y in 0..h.min(rows.len() / w.max(1)) {
        let row = &mut rows[y * w..y * w + w];
        for x in (0..w).step_by(4) {
            let o = tiled(x * 4, y, pitch, swizzled) / 4;
            let n = (w - x).min(4);
            if let Some(t) = tiles.get(o..o + n) {
                row[x..x + n].copy_from_slice(t);
            }
        }
    }
}
