//! The 3D pipeline of Intel's Ivy Bridge graphics chip, played by the processor: the
//! commands and states of a render job (`intel3d`, `intelrender`) carried out as the chip's
//! manuals say, as far as Theos uses them, and nothing taken on trust: a command it doesn't
//! know, a length that's off, a state that points outside the job's memory or asks for
//! something this doesn't model is an error with its reason, not a guess.
//!
//! It stands in for the chip where there is none: tools/chiptest checks what `intel3d`
//! writes with it, and with the boot option "fakeengines" QEMU draws scenes through it (the
//! whole path from an app's 3D stage to its window, but for the chip itself). It models
//! what the commands mean, not the chip's arithmetic: pixels at an edge and the last bit of
//! a colour may differ from the real thing.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::intel3d::{self as g, kernels};

/// The chip's view of memory.
pub trait Memory {
    /// The processor's address of `bytes` bytes at the chip's address `gtt`, if all of them
    /// are memory the chip was given.
    fn at(&self, gtt: u32, bytes: usize) -> Option<*mut u8>;
}

/// What a job did.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Played {
    pub commands: u32,
    pub draws: u32,
    pub triangles: u32,
    pub pixels: u64,
}

/// A step of a pixel program (the X driver's pieces, recognised by their words).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    SrcAffine,
    SrcProjective,
    SrcSample,
    MaskAffine,
    MaskProjective,
    MaskSampleA,
    MaskSample,
    Noca,
    Ca,
    Write,
}

#[derive(Clone, Copy, Default)]
struct Surface {
    format: u32,
    gtt: u32,
    w: u32,
    h: u32,
    pitch: u32,
}

#[derive(Default)]
struct State {
    selected: bool,
    surface_base: Option<u32>,
    cc_viewport: Option<u32>,
    depth: Option<(u32, u32, u32, u32, bool, bool)>,
    marks: Option<(u32, u32)>,
    blend: Option<u32>,
    cc: Option<u32>,
    ds: Option<u32>,
    samplers: Option<u32>,
    table: Option<u32>,
    program: Option<u32>,
    ps_on: bool,
    kill: bool,
    outputs: u32,
    cull: u32,
    rect: Option<[u32; 4]>,
    elements: Vec<(u32, u32, u32)>,
    corners: Option<(u32, u32, u32)>,
    indices: Option<(u32, u32)>,
}

struct Player<'a, M: Memory> {
    mem: &'a M,
    swizzled: bool,
    s: State,
    out: Played,
}

fn word<M: Memory>(mem: &M, gtt: u32) -> Result<u32, String> {
    match mem.at(gtt, 4) {
        // SAFETY: `at` answered for four bytes there.
        Some(p) => Ok(unsafe { (p as *const u32).read_unaligned() }),
        None => Err(format!("{:#x} isn't memory the chip was given", gtt)),
    }
}

/// How long each command Theos sends is (words), by its first word with the length taken
/// off; 0: a pointer command of two words.
const LENGTHS: [(u32, u32); 40] = [
    (g::PIPE_CONTROL, 4),
    (g::MULTISAMPLE, 4),
    (g::SAMPLE_MASK, 2),
    (g::STATE_SIP, 2),
    (g::STATE_BASE_ADDRESS, 10),
    (g::VIEWPORT_POINTERS_CC, 2),
    (g::VIEWPORT_POINTERS_SF_CL, 2),
    (g::PUSH_CONSTANT_ALLOC_PS, 2),
    (g::URB_VS, 2),
    (g::URB_GS, 2),
    (g::URB_HS, 2),
    (g::URB_DS, 2),
    (g::CONSTANT_GS, 7),
    (g::CONSTANT_HS, 7),
    (g::CONSTANT_DS, 7),
    (g::CONSTANT_PS, 7),
    (g::CONSTANT_VS, 7),
    (g::GS, 7),
    (g::HS, 7),
    (g::TE, 4),
    (g::DS, 6),
    (g::VS, 6),
    (g::CLIP, 4),
    (g::STREAMOUT, 3),
    (g::BINDING_TABLE_POINTERS_GS, 2),
    (g::BINDING_TABLE_POINTERS_HS, 2),
    (g::BINDING_TABLE_POINTERS_DS, 2),
    (g::BINDING_TABLE_POINTERS_PS, 2),
    (g::DEPTH_BUFFER, 7),
    (g::STENCIL_BUFFER, 3),
    (g::HIER_DEPTH_BUFFER, 3),
    (g::CLEAR_PARAMS, 3),
    (g::BLEND_STATE_POINTERS, 2),
    (g::CC_STATE_POINTERS, 2),
    (g::DEPTH_STENCIL_STATE_POINTERS, 2),
    (g::SAMPLER_STATE_POINTERS_PS, 2),
    (g::SBE, 14),
    (g::SF, 7),
    (g::WM, 3),
    (g::PS, 8),
];

/// Carry out the job whose commands start at `batch`. `swizzled`: tiled memory is laid out
/// the swizzled way (as `intel3d::tiled`).
pub fn play<M: Memory>(mem: &M, batch: u32, swizzled: bool) -> Result<Played, String> {
    let mut p = Player { mem, swizzled, s: State::default(), out: Played::default() };
    let mut at = batch;
    for _ in 0..1 << 20 {
        let c = word(mem, at)?;
        if c == g::MI_BATCH_BUFFER_END {
            return Ok(p.out);
        }
        if c == g::MI_NOOP {
            at += 4;
            continue;
        }
        let len = if c == g::PIPELINE_SELECT { 1 } else { (c & 0xFF) + 2 };
        let mut w = Vec::with_capacity(len as usize);
        for k in 0..len {
            w.push(word(mem, at + 4 * k)?);
        }
        p.command(&w).map_err(|e| format!("command {} ({:#010x} at {:#x}): {}", p.out.commands, c, at, e))?;
        p.out.commands += 1;
        at += 4 * len;
    }
    Err(String::from("the commands never end"))
}

impl<M: Memory> Player<'_, M> {
    fn words(&self, gtt: u32, n: usize) -> Result<Vec<u32>, String> {
        (0..n).map(|k| word(self.mem, gtt + 4 * k as u32)).collect()
    }

    /// A state's address as a pointer command gives it (bit 0: "changed").
    fn pointer(w: u32) -> Result<u32, String> {
        if w & 1 == 0 {
            return Err(String::from("a state pointer without its \"changed\" bit"));
        }
        Ok(w & !63)
    }

    fn command(&mut self, w: &[u32]) -> Result<(), String> {
        let c = w[0];
        let kind = c & 0xFFFF_0000;
        if c == g::PIPELINE_SELECT {
            self.s.selected = true;
            return Ok(());
        }
        if !self.s.selected && kind != g::PIPE_CONTROL {
            return Err(String::from("before the 3D pipeline was chosen"));
        }
        if kind == g::VERTEX_ELEMENTS {
            if w.len() % 2 != 1 || w.len() < 3 {
                return Err(format!("the corners' layout is {} words long", w.len()));
            }
            self.s.elements.clear();
            for e in w[1..].chunks(2) {
                if e[0] >> 25 & 1 == 0 || e[0] >> 26 != 0 {
                    return Err(format!("a corner element that isn't valid or isn't from buffer 0 ({:#x})", e[0]));
                }
                self.s.elements.push(((e[0] >> 16) & 0x1FF, e[0] & 0xFFF, e[1]));
            }
            return Ok(());
        }
        if kind == g::VERTEX_BUFFERS {
            if w.len() != 5 || w[1] >> 26 != 0 || w[1] >> 14 & 1 == 0 {
                return Err(format!("the corners' buffer isn't given as Theos gives it ({} words, {:#x})", w.len(), w[1]));
            }
            if w[3] < w[2] {
                return Err(String::from("the corners' buffer ends before it starts"));
            }
            self.s.corners = Some((w[2], w[3] - w[2] + 1, w[1] & 0xFFF));
            return Ok(());
        }
        if kind == g::INDEX_BUFFER {
            if w.len() != 3 || (c >> 8) & 3 != 2 || w[2] < w[1] {
                return Err(format!("the corner numbers' buffer isn't given as Theos gives it ({:#x})", c));
            }
            self.s.indices = Some((w[1], w[2] - w[1] + 1));
            return Ok(());
        }
        if kind == g::DRAWING_RECTANGLE {
            if w.len() != 4 || w[3] != 0 {
                return Err(String::from("the drawing rectangle isn't given as Theos gives it"));
            }
            self.s.rect = Some([w[1] & 0xFFFF, w[1] >> 16, w[2] & 0xFFFF, w[2] >> 16]);
            return Ok(());
        }
        if kind == g::PRIMITIVE {
            if w.len() != 7 {
                return Err(format!("a draw of {} words", w.len()));
            }
            return self.draw(w);
        }
        let Some(&(_, len)) = LENGTHS.iter().find(|(k, _)| *k == kind) else {
            return Err(String::from("a command Theos doesn't send"));
        };
        if w.len() as u32 != len {
            return Err(format!("{} words long; it is {}", w.len(), len));
        }
        match kind {
            g::STATE_BASE_ADDRESS => {
                if w[1] != 1 || w[2] & 1 == 0 || w[3] != 1 || w[4] != 1 || w[5] != 1 {
                    return Err(String::from("state addresses not as Theos gives them (all as they are, but the surfaces')"));
                }
                self.s.surface_base = Some(w[2] & !0xFFF);
            }
            g::MULTISAMPLE => {
                if w[1] != 0 {
                    return Err(String::from("more than one sample a pixel isn't modelled"));
                }
            }
            g::SAMPLE_MASK => {
                if w[1] != 1 {
                    return Err(String::from("the sample mask isn't 1"));
                }
            }
            g::VIEWPORT_POINTERS_CC => self.s.cc_viewport = Some(w[1]),
            g::DEPTH_BUFFER => {
                let kind = w[1] >> 29;
                if kind == 7 {
                    self.s.depth = None;
                } else {
                    if kind != 1 || (w[1] >> 18) & 7 != 1 || w[1] >> 22 & 1 != 0 {
                        return Err(format!("a depth buffer that isn't flat, 32-bit float, without a second level ({:#x})", w[1]));
                    }
                    let pitch = (w[1] & 0x3FFFF) + 1;
                    if pitch % 128 != 0 {
                        return Err(format!("a depth buffer's rows of {} bytes: not whole tiles", pitch));
                    }
                    self.s.depth = Some((w[2], pitch, ((w[3] >> 4) & 0x3FFF) + 1, (w[3] >> 18) + 1, w[1] >> 28 & 1 != 0, w[1] >> 27 & 1 != 0));
                }
            }
            g::STENCIL_BUFFER => {
                self.s.marks = if w[2] == 0 {
                    None
                } else {
                    let twice = (w[1] & 0x1FFFF) + 1;
                    if twice % 128 != 0 {
                        return Err(format!("the marks' rows given as {} bytes: not twice whole tiles", twice));
                    }
                    Some((w[2], twice / 2))
                };
            }
            g::HIER_DEPTH_BUFFER => {
                if w[2] != 0 {
                    return Err(String::from("a second-level depth buffer isn't modelled"));
                }
            }
            g::BLEND_STATE_POINTERS => self.s.blend = Some(Self::pointer(w[1])?),
            g::CC_STATE_POINTERS => self.s.cc = Some(Self::pointer(w[1])?),
            g::DEPTH_STENCIL_STATE_POINTERS => self.s.ds = Some(Self::pointer(w[1])?),
            g::SAMPLER_STATE_POINTERS_PS => self.s.samplers = Some(w[1]),
            g::BINDING_TABLE_POINTERS_PS => {
                // (Told to the chip in 16 bits, a multiple of 32, from the surfaces' base.)
                if w[1] >= 1 << 16 || w[1] % 32 != 0 {
                    return Err(format!("a binding table {:#x} from the surfaces' base: the chip is told where in 16 bits", w[1]));
                }
                self.s.table = Some(w[1]);
            }
            g::SBE => {
                self.s.outputs = (w[1] >> 22) & 63;
                if (w[1] >> 4) & 63 != 1 {
                    return Err(String::from("the pixel shader's inputs don't start after the corner's place"));
                }
            }
            g::SF => self.s.cull = (w[2] >> 29) & 3,
            g::WM => {
                self.s.ps_on = w[1] >> 29 & 1 != 0;
                self.s.kill = w[1] >> 25 & 1 != 0;
            }
            g::PS => {
                if w[4] >> 1 & 1 == 0 || w[4] >> 10 & 1 == 0 || (w[5] >> 16) & 0x7F != 6 {
                    return Err(String::from("the pixel shader not started as the X driver's programs need (16 pixels at a time, inputs from register 6)"));
                }
                self.s.program = Some(w[1]);
            }
            g::VS | g::GS | g::HS | g::DS | g::TE | g::CLIP | g::STREAMOUT => {
                if w[1..].iter().any(|&v| v != 0) {
                    return Err(String::from("a stage Theos leaves off is switched on"));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The pieces of the program at `gtt`, up to the one that writes the pixel.
    fn program(&self, gtt: u32) -> Result<Vec<Piece>, String> {
        const PIECES: [(Piece, &[[u32; 4]]); 10] = [
            (Piece::SrcAffine, &kernels::SRC_AFFINE),
            (Piece::SrcProjective, &kernels::SRC_PROJECTIVE),
            (Piece::SrcSample, &kernels::SRC_SAMPLE_ARGB),
            (Piece::MaskAffine, &kernels::MASK_AFFINE),
            (Piece::MaskProjective, &kernels::MASK_PROJECTIVE),
            (Piece::MaskSampleA, &kernels::MASK_SAMPLE_A),
            (Piece::MaskSample, &kernels::MASK_SAMPLE_ARGB),
            (Piece::Noca, &kernels::NOCA),
            (Piece::Ca, &kernels::CA),
            (Piece::Write, &kernels::WRITE),
        ];
        if gtt % 64 != 0 {
            return Err(format!("the program at {:#x} isn't at a 64-byte boundary", gtt));
        }
        let mut list = Vec::new();
        let mut at = gtt;
        'next: for _ in 0..16 {
            for (piece, words) in PIECES {
                let have = self.words(at, words.len() * 4)?;
                if have.iter().zip(words.iter().flatten()).all(|(a, b)| a == b) {
                    list.push(piece);
                    at += words.len() as u32 * 16;
                    if piece == Piece::Write {
                        return Ok(list);
                    }
                    continue 'next;
                }
            }
            return Err(format!("the program at {:#x} isn't made of the X driver's pieces ({} recognised)", gtt, list.len()));
        }
        Err(String::from("a program that never writes its pixel"))
    }

    /// The surface in entry `k` of the binding table.
    fn surface(&self, k: u32) -> Result<Surface, String> {
        let (base, table) = (self.s.surface_base.ok_or("no state addresses given")?, self.s.table.ok_or("no binding table given")?);
        let entry = word(self.mem, base + table + 4 * k)?;
        let w = self.words(base + entry, 8)?;
        if w[0] >> 29 != 1 || w[0] & 0x3FFFF != 0 || w[4..].iter().any(|&v| v != 0) {
            return Err(format!("surface {} isn't a plain flat picture ({:#x})", k, w[0]));
        }
        let s = Surface { format: (w[0] >> 18) & 0x1FF, gtt: w[1], w: (w[2] & 0x3FFF) + 1, h: ((w[2] >> 16) & 0x3FFF) + 1, pitch: (w[3] & 0x3FFFF) + 1 };
        let bpp = if s.format == g::Format::A8 as u32 { 1 } else { 4 };
        if s.format != g::Format::Bgra as u32 && s.format != g::Format::Bgrx as u32 && s.format != g::Format::A8 as u32 {
            return Err(format!("surface {}'s format {:#x} isn't one Theos uses", k, s.format));
        }
        if s.pitch < s.w * bpp {
            return Err(format!("surface {}: rows of {} bytes for {} pixels", k, s.pitch, s.w));
        }
        Ok(s)
    }

    fn draw(&mut self, w: &[u32]) -> Result<(), String> {
        let topology = w[1] & 0x3F;
        let indexed = w[1] >> 8 & 1 != 0;
        if topology != 0x04 && topology != 0x0F {
            return Err(format!("a draw of shape {:#x}: only triangle lists and rectangle lists are modelled", topology));
        }
        if w[4] != 1 || w[5] != 0 {
            return Err(String::from("a draw of more than one instance"));
        }
        let (count, first, base) = (w[2], w[3], w[6]);
        let s = &self.s;
        if !s.ps_on {
            return Err(String::from("a draw with the pixel shader off"));
        }
        let pieces = self.program(s.program.ok_or("no pixel shader given")?)?;
        let has_mask = pieces.iter().any(|p| matches!(p, Piece::MaskAffine | Piece::MaskProjective));
        if s.outputs != if has_mask { 2 } else { 1 } {
            return Err(format!("the program takes {} sets of coordinates; {} are handed on", if has_mask { 2 } else { 1 }, s.outputs));
        }
        if s.elements.len() != 2 + s.outputs as usize {
            return Err(format!("{} corner elements for a header, a place and {} sets of coordinates", s.elements.len(), s.outputs));
        }
        let (vb, vb_bytes, stride) = s.corners.ok_or("no corners' buffer given")?;
        if stride == 0 {
            return Err(String::from("corners of no size"));
        }
        // The states this draw goes by.
        let blend = self.words(s.blend.ok_or("no blend state given")?, 2)?;
        let cc = self.words(s.cc.ok_or("no colour state given")?, 2)?;
        let ds = self.words(s.ds.ok_or("no depth state given")?, 3)?;
        let dst = self.surface(0)?;
        if dst.format == g::Format::A8 as u32 {
            return Err(String::from("drawing into a picture of opacity only"));
        }
        let rect = s.rect.ok_or("no drawing rectangle given")?;
        if rect[2] >= dst.w || rect[3] >= dst.h {
            return Err(format!("the drawing rectangle ({}x{}) is larger than what's drawn into ({}x{})", rect[2] + 1, rect[3] + 1, dst.w, dst.h));
        }
        let dst_p = self.mem.at(dst.gtt, (dst.pitch * dst.h) as usize).ok_or("what's drawn into isn't all memory the chip was given")? as *mut u32;
        let samp = |k: u32| -> Result<(Surface, bool, bool, *const u8), String> {
            let surf = self.surface(1 + k)?;
            let st = self.words(s.samplers.ok_or("no samplers given")? + 16 * k, 4)?;
            let (mag, min, mip) = ((st[0] >> 17) & 7, (st[0] >> 14) & 7, (st[0] >> 20) & 3);
            if mag != min || mag > 1 || mip != 0 {
                return Err(format!("sampler {} filters in a way that isn't modelled ({:#x})", k, st[0]));
            }
            let wrap = st[3] & 7;
            if (wrap != 0 && wrap != 2) || (st[3] >> 3) & 7 != wrap {
                return Err(format!("sampler {} neither repeats nor clamps ({:#x})", k, st[3]));
            }
            let p = self.mem.at(surf.gtt, (surf.pitch * surf.h) as usize).ok_or_else(|| format!("picture {} isn't all memory the chip was given", k))?;
            Ok((surf, mag == 1, wrap == 0, p as *const u8))
        };
        let src = samp(0)?;
        let mask = if has_mask { Some(samp(1)?) } else { None };
        // Depth and marks.
        let depth_on = ds[2] >> 31 != 0;
        let depth = match (depth_on, s.depth) {
            (false, _) => None,
            (true, None) => return Err(String::from("a depth test with no depth buffer")),
            (true, Some((gtt, pitch, w, h, write, _))) => {
                if w < rect[2] + 1 || h < rect[3] + 1 {
                    return Err(format!("the depth buffer ({}x{}) is smaller than the drawing rectangle", w, h));
                }
                let bytes = pitch * h.next_multiple_of(32);
                let p = self.mem.at(gtt, bytes as usize).ok_or("the depth buffer isn't all memory the chip was given")? as *mut f32;
                if s.cc_viewport.is_none() {
                    return Err(String::from("a depth test with no depth range given"));
                }
                Some((p, pitch as usize, (ds[2] >> 27) & 7, ds[2] >> 26 & 1 != 0 && write))
            }
        };
        let marks_on = ds[0] >> 31 != 0;
        let marks = match (marks_on, s.marks, s.depth) {
            (false, _, _) => None,
            (true, Some((gtt, pitch)), Some((_, _, _, _, _, write))) => {
                let rows = (rect[3] + 1).next_multiple_of(64);
                let p = self.mem.at(gtt, (pitch * rows) as usize).ok_or("the marks aren't all memory the chip was given")?;
                if ds[0] >> 15 & 1 != 0 {
                    return Err(String::from("marks tested differently from behind aren't modelled"));
                }
                let (func, fail, zfail, pass) = ((ds[0] >> 28) & 7, (ds[0] >> 25) & 7, (ds[0] >> 22) & 7, (ds[0] >> 19) & 7);
                if [fail, zfail, pass].iter().any(|&o| o != g::KEEP && o != g::REPLACE) {
                    return Err(String::from("a mark changed in a way that isn't modelled"));
                }
                Some((p, pitch as usize, func, [fail, zfail, pass], ds[0] >> 18 & 1 != 0 && write, (cc[0] >> 24) as u8, (ds[1] >> 24) as u8, (ds[1] >> 16) as u8))
            }
            _ => return Err(String::from("a marks test with no marks (or no depth buffer to say they may be written)")),
        };
        // Blending.
        let blend_on = blend[0] >> 31 != 0;
        let (fs, fd, fas, fad) = if !blend_on {
            (g::ONE, g::ZERO, g::ONE, g::ZERO)
        } else {
            if (blend[0] >> 11) & 7 != 0 || (blend[0] >> 26) & 7 != 0 {
                return Err(String::from("a blend that isn't a sum"));
            }
            let (src, dst) = ((blend[0] >> 5) & 31, blend[0] & 31);
            if blend[0] >> 30 & 1 != 0 { (src, dst, (blend[0] >> 20) & 31, (blend[0] >> 15) & 31) } else { (src, dst, src, dst) }
        };
        for f in [fs, fd, fas, fad] {
            if ![g::ONE, g::ZERO, g::SRC_ALPHA, g::INV_SRC_ALPHA].contains(&f) {
                return Err(format!("blend factor {:#x} isn't modelled", f));
            }
        }
        let alpha_test = blend[1] >> 16 & 1 != 0;
        if alpha_test && !s.kill {
            return Err(String::from("an opacity test without the pixel shader told its pixels may be dropped"));
        }
        if alpha_test && cc[0] & 1 != 0 {
            return Err(String::from("an opacity test against a float isn't modelled"));
        }
        let (alpha_func, alpha_ref) = ((blend[1] >> 13) & 7, cc[1] & 255);
        // The corners: each element's four numbers.
        let ne = s.elements.len();
        let corner = |n: u32| -> Result<[[f32; 4]; 4], String> {
            let mut out = [[0.0f32; 4]; 4];
            for (e, &(format, offset, controls)) in s.elements.iter().enumerate() {
                let have = match format {
                    g::R32G32_FLOAT => 2,
                    g::R32G32B32_FLOAT => 3,
                    _ => return Err(format!("corner format {:#x} isn't modelled", format)),
                };
                let at = n as u64 * stride as u64 + offset as u64;
                if at + have * 4 > vb_bytes as u64 {
                    return Err(format!("corner {} is beyond the corners' buffer", n));
                }
                for k in 0..4u64 {
                    out[e][k as usize] = match (controls >> (28 - 4 * k)) & 7 {
                        1 if k < have => f32::from_bits(word(self.mem, vb + (at + 4 * k) as u32)?),
                        2 => 0.0,
                        3 => 1.0,
                        other => return Err(format!("corner element {} takes its number {} in a way that isn't modelled ({})", e, k, other)),
                    };
                }
            }
            Ok(out)
        };
        let number = |k: u32| -> Result<u32, String> {
            if !indexed {
                return Ok(first + k);
            }
            let (ib, ib_bytes) = s.indices.ok_or("corners by number with no numbers' buffer")?;
            let at = (first as u64 + k as u64) * 4;
            if at + 4 > ib_bytes as u64 {
                return Err(format!("corner number {} is beyond the numbers' buffer", first + k));
            }
            word(self.mem, ib + at as u32)?.checked_add(base).ok_or_else(|| String::from("a corner number too large"))
        };
        let per = 3;
        let swz = self.swizzled;
        let mut pixels = 0u64;
        let mut tris = 0u32;
        for t in 0..count / per {
            let mut v = [corner(number(t * 3)?)?, corner(number(t * 3 + 1)?)?, corner(number(t * 3 + 2)?)?];
            // A rectangle is given by three of its corners (the fourth is opposite the
            // second): two triangles.
            let halves: &[[usize; 3]] = if topology == 0x0F { &[[0, 1, 2], [0, 2, 3]] } else { &[[0, 1, 2]] };
            let mut fourth = v[0];
            if topology == 0x0F {
                for e in 0..ne {
                    for k in 0..4 {
                        fourth[e][k] = v[0][e][k] - v[1][e][k] + v[2][e][k];
                    }
                }
            }
            let all = [v[0], v[1], v[2], fourth];
            for half in halves {
                v = [all[half[0]], all[half[1]], all[half[2]]];
                tris += 1;
                let pos = [v[0][1], v[1][1], v[2][1]];
                if pos.iter().any(|p| p[3] != 1.0) {
                    return Err(String::from("a corner whose place is to be divided through: not modelled"));
                }
                if pos.iter().any(|p| !(p[0].abs() < 16384.0 && p[1].abs() < 16384.0) || !p[2].is_finite()) {
                    return Err(format!("a corner off the chip's sheet ({}, {}, {})", pos[0][0], pos[0][1], pos[0][2]));
                }
                let (x, y) = ([pos[0][0] as f64, pos[1][0] as f64, pos[2][0] as f64], [pos[0][1] as f64, pos[1][1] as f64, pos[2][1] as f64]);
                let area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
                if area == 0.0 {
                    continue;
                }
                // (Both faces are drawn unless the state says otherwise: Theos drops what
                // faces away before the chip sees it.)
                if s.cull != 1 {
                    return Err(String::from("the chip told to drop triangles by their facing: not modelled"));
                }
                let x0 = (libm::floor(x.iter().cloned().fold(f64::MAX, f64::min)) as i64).max(rect[0] as i64);
                let x1 = (libm::ceil(x.iter().cloned().fold(f64::MIN, f64::max)) as i64).min(rect[2] as i64);
                let y0 = (libm::floor(y.iter().cloned().fold(f64::MAX, f64::min)) as i64).max(rect[1] as i64);
                let y1 = (libm::ceil(y.iter().cloned().fold(f64::MIN, f64::max)) as i64).min(rect[3] as i64);
                // Edge k runs from corner k+1 to k+2; inside is where all three are positive
                // (or zero on a top or left edge).
                let sign = if area > 0.0 { 1.0 } else { -1.0 };
                let edge = |k: usize, px: f64, py: f64| -> (f64, bool) {
                    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                    let (dx, dy) = ((x[b] - x[a]) * sign, (y[b] - y[a]) * sign);
                    (dx * (py - y[a]) - dy * (px - x[a]), dy < 0.0 || (dy == 0.0 && dx > 0.0))
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
                        let e = [edge(0, cx, cy), edge(1, cx, cy), edge(2, cx, cy)];
                        if e.iter().any(|&(v, top_left)| v < 0.0 || (v == 0.0 && !top_left)) {
                            continue;
                        }
                        let b = [(e[0].0 / (area * sign)) as f32, (e[1].0 / (area * sign)) as f32, (e[2].0 / (area * sign)) as f32];
                        let at = |e: usize, k: usize| v[0][e][k] * b[0] + v[1][e][k] * b[1] + v[2][e][k] * b[2];
                        let z = at(1, 2).clamp(0.0, 1.0);
                        // The program.
                        let (mut uv, mut muv) = ([0.0f32; 2], [0.0f32; 2]);
                        let (mut c, mut m) = ([0.0f32; 4], [0.0f32; 4]);
                        for piece in &pieces {
                            match piece {
                                Piece::SrcAffine => uv = [at(2, 0), at(2, 1)],
                                Piece::SrcProjective => uv = [at(2, 0) / at(2, 2), at(2, 1) / at(2, 2)],
                                Piece::MaskAffine => muv = [at(3, 0), at(3, 1)],
                                Piece::MaskProjective => muv = [at(3, 0) / at(3, 2), at(3, 1) / at(3, 2)],
                                Piece::SrcSample => c = sample(&src, uv),
                                Piece::MaskSample => m = sample(mask.as_ref().unwrap(), muv),
                                Piece::MaskSampleA => m = [0.0, 0.0, 0.0, sample(mask.as_ref().unwrap(), muv)[3]],
                                Piece::Noca => c = [c[0] * m[3], c[1] * m[3], c[2] * m[3], c[3] * m[3]],
                                Piece::Ca => c = [c[0] * m[0], c[1] * m[1], c[2] * m[2], c[3] * m[3]],
                                Piece::Write => {}
                            }
                        }
                        if alpha_test && !compare(alpha_func, (c[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u32, alpha_ref) {
                            continue;
                        }
                        // The marks, then depth; what each leaves of the mark.
                        let (ux, uy) = (px as usize, py as usize);
                        let mark_at = marks.map(|(p, pitch, ..)| unsafe { p.add(uy * pitch + ux) });
                        // (Its 16-byte piece's place in the tiled layout, and its own place in the piece.)
                        let depth_at = depth.map(|(p, pitch, ..)| unsafe { (p as *mut u8).add(g::tiled(ux * 4, uy, pitch, swz) + (ux * 4) % 16) as *mut f32 });
                        let mut seen = true;
                        if let (Some((_, _, func, ops, write, reference, test, wmask)), Some(mp)) = (marks, mark_at) {
                            // SAFETY: inside the marks (the drawing rectangle is).
                            let old = unsafe { *mp };
                            let ok = compare(func, (reference & test) as u32, (old & test) as u32);
                            let deep = ok && depth_at.zip(depth).is_none_or(|(dp, (_, _, f, _))| compare_f(f, z, unsafe { dp.read_unaligned() }));
                            let op = if !ok { ops[0] } else if !deep { ops[1] } else { ops[2] };
                            if write && op == g::REPLACE {
                                unsafe { *mp = (old & !wmask) | (reference & wmask) };
                            }
                            seen = ok && deep;
                        } else if let (Some(dp), Some((_, _, f, _))) = (depth_at, depth) {
                            // SAFETY: inside the depth buffer (it's as large as the rectangle).
                            seen = compare_f(f, z, unsafe { dp.read_unaligned() });
                        }
                        if !seen {
                            continue;
                        }
                        if let (Some(dp), Some((_, _, _, true))) = (depth_at, depth) {
                            unsafe { dp.write_unaligned(z) };
                        }
                        // SAFETY: inside what's drawn into.
                        let out = unsafe { (dst_p as *mut u8).add(uy * dst.pitch as usize + ux * 4) as *mut u32 };
                        let old = unsafe { out.read_unaligned() };
                        let d = [((old >> 16) & 255) as f32 / 255.0, ((old >> 8) & 255) as f32 / 255.0, (old & 255) as f32 / 255.0, (old >> 24) as f32 / 255.0];
                        let c = c.map(|v| v.clamp(0.0, 1.0));
                        let factor = |f: u32| match f {
                            g::ONE => 1.0,
                            g::SRC_ALPHA => c[3],
                            g::INV_SRC_ALPHA => 1.0 - c[3],
                            _ => 0.0,
                        };
                        let mix = |k: usize, fs: u32, fd: u32| (((c[k] * factor(fs) + d[k] * factor(fd)).clamp(0.0, 1.0)) * 255.0 + 0.5) as u32;
                        let px = mix(3, fas, fad) << 24 | mix(0, fs, fd) << 16 | mix(1, fs, fd) << 8 | mix(2, fs, fd);
                        unsafe { out.write_unaligned(px) };
                        pixels += 1;
                    }
                }
            }
        }
        self.out.draws += 1;
        self.out.triangles += tris;
        self.out.pixels += pixels;
        Ok(())
    }
}

fn compare(func: u32, a: u32, b: u32) -> bool {
    match func {
        g::ALWAYS => true,
        g::LESS => a < b,
        g::EQUAL => a == b,
        g::LEQUAL => a <= b,
        g::GREATER => a > b,
        g::NOTEQUAL => a != b,
        7 => a >= b,
        _ => false,
    }
}

fn compare_f(func: u32, a: f32, b: f32) -> bool {
    match func {
        g::ALWAYS => true,
        g::LESS => a < b,
        g::EQUAL => a == b,
        g::LEQUAL => a <= b,
        g::GREATER => a > b,
        g::NOTEQUAL => a != b,
        7 => a >= b,
        _ => false,
    }
}

/// A picture's colour (red, green, blue, opacity) at (u, v), each from 0 to 1 across it.
fn sample(s: &(Surface, bool, bool, *const u8), uv: [f32; 2]) -> [f32; 4] {
    let (surf, linear, repeat, p) = s;
    let (w, h) = (surf.w as i64, surf.h as i64);
    let texel = |x: i64, y: i64| -> [f32; 4] {
        let (x, y) = if *repeat { (x.rem_euclid(w), y.rem_euclid(h)) } else { (x.clamp(0, w - 1), y.clamp(0, h - 1)) };
        // SAFETY: inside the picture, all of which the chip was given.
        unsafe {
            let row = p.add(y as usize * surf.pitch as usize);
            if surf.format == g::Format::A8 as u32 {
                return [0.0, 0.0, 0.0, *row.add(x as usize) as f32 / 255.0];
            }
            let v = (row.add(x as usize * 4) as *const u32).read_unaligned();
            let a = if surf.format == g::Format::Bgrx as u32 { 1.0 } else { (v >> 24) as f32 / 255.0 };
            [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a]
        }
    };
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return [0.0; 4];
    }
    let (fx, fy) = (uv[0] as f64 * w as f64, uv[1] as f64 * h as f64);
    if !linear {
        return texel(libm::floor(fx) as i64, libm::floor(fy) as i64);
    }
    let (fx, fy) = (fx - 0.5, fy - 0.5);
    let (x0, y0) = (libm::floor(fx), libm::floor(fy));
    let (ax, ay) = ((fx - x0) as f32, (fy - y0) as f32);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (a, b, c, d) = (texel(x0, y0), texel(x0 + 1, y0), texel(x0, y0 + 1), texel(x0 + 1, y0 + 1));
    core::array::from_fn(|k| (a[k] * (1.0 - ax) + b[k] * ax) * (1.0 - ay) + (c[k] * (1.0 - ax) + d[k] * ax) * ay)
}
