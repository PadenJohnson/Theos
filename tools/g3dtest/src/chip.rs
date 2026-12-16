//! The graphics chip's path, checked without the chip: the commands `intel3d` writes for a
//! scene are carried out by `intel3dplay` (which takes no command on trust), first on
//! squares whose pixels are worked out by hand, then behind the 3D stage's four calls for a
//! chip, where whole scenes are drawn both ways (the processor's, and through the pretend
//! chip) and the pictures compared.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Mutex;

use crate::g3d;
use crate::g3d::chip as stagechip;
use crate::intel3d::*;
use crate::intel3dplay::{self, Memory, Played};

/// Memory as the chip would see it: blocks at page boundaries, a page between them that is
/// nobody's (running off the end of one is caught).
pub struct Arena {
    blocks: RefCell<Vec<(u32, *mut u8, usize)>>,
    next: Cell<u32>,
}
// SAFETY: only ever used behind the pretend chip's lock, or by one thread.
unsafe impl Send for Arena {}
unsafe impl Sync for Arena {}

impl Arena {
    pub fn new() -> Arena {
        Arena { blocks: Default::default(), next: Cell::new(0x10_0000) }
    }
    pub fn take(&self, bytes: usize) -> u32 {
        let bytes = bytes.div_ceil(4096).max(1) * 4096;
        let p = Box::leak(vec![0u8; bytes].into_boxed_slice()).as_mut_ptr();
        let at = self.next.get();
        self.next.set(at + bytes as u32 + 4096);
        self.blocks.borrow_mut().push((at, p, bytes));
        at
    }
    #[allow(clippy::mut_from_ref)]
    pub fn words(&self, gtt: u32, n: usize) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.at(gtt, n * 4).expect("not memory") as *mut u32, n) }
    }
    #[allow(clippy::mut_from_ref)]
    pub fn bytes(&self, gtt: u32, n: usize) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.at(gtt, n).expect("not memory"), n) }
    }
}

impl Memory for Arena {
    fn at(&self, gtt: u32, bytes: usize) -> Option<*mut u8> {
        self.blocks.borrow().iter().find(|&&(at, _, len)| gtt >= at && (gtt - at) as usize + bytes <= len).map(|&(at, p, _)| unsafe { p.add((gtt - at) as usize) })
    }
}

/// A block that grows when more is asked of it.
#[derive(Default)]
struct Grows {
    gtt: u32,
    bytes: usize,
}

impl Grows {
    fn of(&mut self, mem: &Arena, bytes: usize) -> u32 {
        if bytes > self.bytes || self.bytes == 0 {
            self.bytes = bytes.next_power_of_two().max(4096);
            self.gtt = mem.take(self.bytes);
        }
        self.gtt
    }
}

/// Everything a scene needs, in an arena: what's drawn into, depths, marks, the light
/// picture, white, the program.
pub struct Rig {
    pub mem: std::sync::Arc<Arena>,
    pub w: u32,
    pub h: u32,
    to: Surf,
    buffers: Buffers,
    light: Surf,
    white: Surf,
    program: u32,
    rows: u32,
    /// The chip keeps marks (else it's given no stencil buffer, as a chip whose marks failed
    /// their test isn't).
    pub with_marks: Cell<bool>,
    state: RefCell<Grows>,
    corners: RefCell<Grows>,
    indices: RefCell<Grows>,
    batch: RefCell<Grows>,
}

impl Rig {
    pub fn new(w: u32, h: u32, rows: u32) -> Rig {
        Rig::new_in(std::sync::Arc::new(Arena::new()), w, h, rows)
    }
    /// In memory that holds other things too (the pretend chip's pictures).
    pub fn new_in(mem: std::sync::Arc<Arena>, w: u32, h: u32, rows: u32) -> Rig {
        let to = Surf { gtt: mem.take((w * h * 4) as usize), w, h, pitch: w * 4, format: Format::Bgra };
        let (dp, dr) = depth_layout(w, h);
        let (mp, mr) = marks_layout(w, h);
        let buffers = Buffers { depth: mem.take((dp * dr) as usize), depth_pitch: dp, marks: Some((mem.take((mp * mr) as usize), mp)) };
        let lw = stagechip::LIGHT_W as u32;
        let light = Surf { gtt: mem.take((lw * rows * 4) as usize), w: lw, h: rows, pitch: lw * 4, format: Format::Bgra };
        let white = Surf { gtt: mem.take(4096), w: 1, h: 1, pitch: 4, format: Format::Bgra };
        mem.words(white.gtt, 1)[0] = 0xFFFF_FFFF;
        let prog = program();
        let program = mem.take(prog.len() * 4);
        mem.words(program, prog.len()).copy_from_slice(&prog);
        let rig = Rig { mem, w, h, to, buffers, light, white, program, rows, with_marks: Cell::new(true), state: Default::default(), corners: Default::default(), indices: Default::default(), batch: Default::default() };
        rig.clear(0xFF00_0000);
        rig
    }
    pub fn colour(&self) -> &mut [u32] {
        self.mem.words(self.to.gtt, (self.w * self.h) as usize)
    }
    fn depth_words(&self) -> &mut [u32] {
        let (dp, dr) = depth_layout(self.w, self.h);
        self.mem.words(self.buffers.depth, (dp * dr / 4) as usize)
    }
    pub fn depth_far(&self) {
        self.depth_words().fill(1.0f32.to_bits());
    }
    pub fn marks_none(&self) {
        let (mp, mr) = marks_layout(self.w, self.h);
        self.mem.bytes(self.buffers.marks.unwrap().0, (mp * mr) as usize).fill(0);
    }
    pub fn clear(&self, colour: u32) {
        self.colour().fill(colour);
        self.depth_far();
        self.marks_none();
    }
    /// A row of the light picture: `colour` from black to full, its opacity `alpha`.
    fn light_row(&self, row: u32, colour: [f32; 3], alpha: f32) {
        let lw = stagechip::LIGHT_W;
        let px = self.mem.words(self.light.gtt + row * lw as u32 * 4, lw);
        for (i, p) in px.iter_mut().enumerate() {
            let l = i as f32 / (lw - 1) as f32;
            let c = |v: f32| ((v * l).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
            *p = ((alpha * 255.0 + 0.5) as u32) << 24 | c(colour[0]) << 16 | c(colour[1]) << 8 | c(colour[2]);
        }
    }
    /// The light picture's coordinates for brightness `l` in `row`.
    fn lit(&self, l: f32, row: u32) -> [f32; 2] {
        [stagechip::Queue::along(l), (row as f32 + 0.5) / self.rows as f32]
    }
    pub fn run(&self, pictures: &[Surf], parts: &[Part], corners: &[f32], indices: &[u32]) -> Result<Played, String> {
        let state = self.state.borrow_mut().of(&self.mem, state_words(parts.len(), pictures.len()) * 4);
        let cs = self.corners.borrow_mut().of(&self.mem, corners.len() * 4);
        for (w, f) in self.mem.words(cs, corners.len()).iter_mut().zip(corners) {
            *w = f.to_bits();
        }
        let ix = self.indices.borrow_mut().of(&self.mem, indices.len() * 4);
        self.mem.words(ix, indices.len()).copy_from_slice(indices);
        let at = Places { state, program: self.program, corners: cs, corner_bytes: corners.len() as u32 * 4, indices: ix, index_bytes: indices.len() as u32 * 4 };
        // (The marks only where a part asks for them, as the kernel gives them.)
        let buffers = Buffers { marks: self.buffers.marks.filter(|_| self.with_marks.get()), ..self.buffers };
        let (st, cmds) = scene(&self.to, &buffers, &self.light, &self.white, pictures, parts, &at);
        if st.len() > state_words(parts.len(), pictures.len()) || cmds.len() > batch_words(parts.len()) {
            return Err(format!("{} words of states and {} of commands: more than allowed for ({} and {})", st.len(), cmds.len(), state_words(parts.len(), pictures.len()), batch_words(parts.len())));
        }
        self.mem.words(state, st.len()).copy_from_slice(&st);
        let batch = self.batch.borrow_mut().of(&self.mem, cmds.len() * 4);
        self.mem.words(batch, cmds.len()).copy_from_slice(&cmds);
        intel3dplay::play(&*self.mem, batch, false)
    }
    fn px(&self, x: u32, y: u32) -> u32 {
        self.colour()[(y * self.w + x) as usize]
    }
    pub fn depth_out(&self, rows: &mut [u32]) {
        let (dp, _) = depth_layout(self.w, self.h);
        from_tiles(self.depth_words(), dp as usize, false, rows, self.w as usize, self.h as usize);
    }
    pub fn depth_in(&self, rows: &[u32]) {
        let (dp, _) = depth_layout(self.w, self.h);
        to_tiles(rows, self.w as usize, self.h as usize, self.depth_words(), dp as usize, false);
    }
    fn depth(&self) -> Vec<f32> {
        let mut rows = vec![0u32; (self.w * self.h) as usize];
        self.depth_out(&mut rows);
        rows.into_iter().map(f32::from_bits).collect()
    }
}

/// A flat square: four corners and two triangles. `l`: the light's place (the same at every
/// corner); `shine` likewise.
fn square(x0: f32, y0: f32, x1: f32, y1: f32, z: f32, l: [f32; 2], shine: [f32; 2]) -> Vec<f32> {
    let c = |x: f32, y: f32, s: f32, t: f32| [x, y, z, s, t, 1.0, l[0], l[1], 1.0, shine[0], shine[1], 1.0];
    [c(x0, y0, 0.0, 0.0), c(x1, y0, 1.0, 0.0), c(x1, y1, 1.0, 1.0), c(x0, y1, 0.0, 1.0)].concat()
}
const SQUARE: [u32; 6] = [0, 1, 2, 0, 2, 3];

fn apart(a: u32, b: u32) -> u32 {
    (0..4).map(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255)).max().unwrap()
}

pub struct Checks;

impl Checks {
    pub fn check(&mut self, what: &str, ok: bool, detail: String) {
        crate::check(what, ok, detail);
    }
    fn near(&mut self, what: &str, got: u32, want: u32, by: u32) {
        self.check(what, apart(got, want) <= by, format!("{:#010x}, worked out {:#010x}", got, want));
    }
}

fn solid(picture: u32, first: u32, count: u32, base: u32) -> Part {
    Part { picture, filter: Filter::Linear, mix: Mix::Copy, depth: Depth::Solid, cutout: false, mark: 0, highlight: false, first, count, base }
}

/// The commands for squares, played, against what's worked out by hand.
pub fn commands(c: &mut Checks) {
    // The tiled layout: there and back, every place its own.
    for swz in [false, true] {
        let (w, h) = (301usize, 77usize);
        let (pitch, rows) = depth_layout(w as u32, h as u32);
        let src: Vec<u32> = (0..w * h).map(|i| (i as u32).wrapping_mul(2654435761)).collect();
        let mut tiles = vec![0u32; (pitch * rows / 4) as usize];
        to_tiles(&src, w, h, &mut tiles, pitch as usize, swz);
        let mut back = vec![0u32; w * h];
        from_tiles(&tiles, pitch as usize, swz, &mut back, w, h);
        c.check("tiles there and back", back == src, format!("swizzled {}", swz));
        let mut seen = std::collections::HashSet::new();
        let unique = (0..h).all(|y| (0..w * 4).step_by(16).all(|x| seen.insert(tiled(x, y, pitch as usize, swz))));
        c.check("every piece of a tiled row has its own place", unique, format!("swizzled {}", swz));
        c.check("tiled places stay inside", seen.iter().all(|&o| o + 16 <= (pitch * rows) as usize), String::new());
    }

    // A solid square: the picture times a light row; then its highlight.
    let rig = Rig::new(64, 48, 4);
    rig.light_row(0, [1.0, 0.5, 0.25], 0.75);
    rig.light_row(1, [1.0, 1.0, 1.0], 1.0);
    rig.light_row(2, [0.0, 0.0, 0.0], 0.5);
    rig.light_row(3, [0.2, 0.4, 0.8], 0.5);
    // A picture of four plain quarters, one a hole.
    let pic = Surf { gtt: rig.mem.take(16 * 16 * 4), w: 16, h: 16, pitch: 64, format: Format::Bgra };
    const QUARTERS: [u32; 4] = [0xFFC0_8040, 0xFF40_C080, 0xFF80_40C0, 0x0000_0000];
    for (i, p) in rig.mem.words(pic.gtt, 256).iter_mut().enumerate() {
        *p = QUARTERS[(i / 16 / 8) * 2 + (i % 16) / 8];
    }
    let corners = square(8.0, 8.0, 40.0, 40.0, 0.5, rig.lit(0.5, 0), rig.lit(0.25, 1));
    let ix = SQUARE.to_vec();
    let played = rig.run(&[pic], &[solid(0, 0, 6, 0)], &corners, &ix);
    c.check("a solid square is played", played.is_ok(), format!("{:?}", played));
    // Quarter 0 (0xC08040) times (1, 0.5, 0.25) at half light: (0x60, 0x20, 0x08); opacity 0.75.
    c.near("picture times coloured light", rig.px(12, 12), 0xBF60_2008, 3);
    c.near("the second quarter", rig.px(36, 12), 0xBF20_3010, 3);
    c.check("nothing outside the square", rig.px(4, 4) == 0xFF00_0000 && rig.px(41, 20) == 0xFF00_0000 && rig.px(20, 41) == 0xFF00_0000, format!("{:#x}", rig.px(41, 20)));
    c.check("the square's edge pixels", rig.px(8, 8) != 0xFF00_0000 && rig.px(39, 39) != 0xFF00_0000, format!("{:#x} {:#x}", rig.px(8, 8), rig.px(39, 39)));
    let d = rig.depth();
    c.check("its depth remembered", d[12 * 64 + 12] == 0.5 && d[4 * 64 + 4] == 1.0, format!("{} {}", d[12 * 64 + 12], d[4 * 64 + 4]));
    // (Without the opacity test, the hole is drawn: black, clear.)
    c.near("a hole drawn when not tested for", rig.px(36, 36), 0x0000_0000, 1);

    // The highlight: a second pass over the same triangles, white at a quarter, added; the
    // top byte kept.
    rig.clear(0xFF00_0000);
    let hl = Part { mix: Mix::Add, depth: Depth::Same, highlight: true, ..solid(0, 0, 6, 0) };
    let played = rig.run(&[pic], &[solid(0, 0, 6, 0), hl], &corners, &ix);
    c.check("a highlight pass is played", played.as_ref().is_ok_and(|p| p.draws == 2), format!("{:?}", played));
    c.near("the highlight added, the top byte kept", rig.px(12, 12), 0xBFA0_6048, 3);
    c.check("no highlight outside", rig.px(4, 4) == 0xFF00_0000, format!("{:#x}", rig.px(4, 4)));

    // Holes: nothing drawn or remembered there, so what's behind shows.
    let far = square(0.0, 0.0, 64.0, 48.0, 0.9, rig.lit(1.0, 3), rig.lit(0.0, 1));
    let n = (corners.len() / CORNER) as u32;
    let mut both = corners.clone();
    both.extend_from_slice(&far);
    let cut = Part { cutout: true, ..solid(0, 0, 6, 0) };
    let back = Part { filter: Filter::Nearest, ..solid(WHITE, 0, 6, n) };
    for order in 0..2 {
        rig.clear(0xFF00_0000);
        let parts = if order == 0 { vec![cut, back] } else { vec![back, cut] };
        let played = rig.run(&[pic], &parts, &both, &ix);
        c.check("a square with a hole over a far one", played.is_ok(), format!("{:?}", played));
        // The far square: white times (0.2, 0.4, 0.8) at full light, opacity 0.5.
        c.near("the far square through the hole", rig.px(36, 36), 0x8033_66CC, 3);
        c.near("the near square where it's solid", rig.px(12, 12), 0xBF60_2008, 3);
        c.near("the far square beside it", rig.px(50, 10), 0x8033_66CC, 3);
        let d = rig.depth();
        c.check("depth at the hole is the far square's", d[36 * 64 + 36] == 0.9 && d[12 * 64 + 12] == 0.5, format!("{} {} (order {})", d[36 * 64 + 36], d[12 * 64 + 12], order));
    }

    // See-through: laid over by opacity, nothing remembered, the top byte kept.
    rig.clear(0xFF00_0000);
    let glass = Part { mix: Mix::Over, depth: Depth::Seen, ..solid(WHITE, 0, 6, 0) };
    let glass_corners = square(8.0, 8.0, 40.0, 40.0, 0.5, rig.lit(1.0, 3), rig.lit(0.0, 1));
    let mut two = glass_corners.clone();
    two.extend_from_slice(&far);
    let second = solid(WHITE, 0, 6, 4);
    // The far square first (light row 3: (0.2, 0.4, 0.8), opacity 0.5), then the glass (the
    // same colour at opacity 0.5 over it: the same colour again).
    let played = rig.run(&[], &[second, glass], &two, &ix);
    c.check("glass over a solid square", played.is_ok(), format!("{:?}", played));
    c.near("glass of the same colour changes nothing, top byte kept", rig.px(20, 20), 0x8033_66CC, 3);
    rig.clear(0xFF80_8080);
    let played = rig.run(&[], &[glass], &glass_corners, &ix);
    c.check("glass alone", played.is_ok(), format!("{:?}", played));
    // Half of (0x33, 0x66, 0xCC) over grey 0x80: (0x5A, 0x73, 0xA6); top byte stays FF.
    c.near("glass over grey", rig.px(20, 20), 0xFF5A_73A6, 3);
    c.check("glass isn't remembered", rig.depth()[20 * 64 + 20] == 1.0, String::new());
    // Glass behind something solid isn't seen; light added by opacity is half of it.
    rig.clear(0xFF00_0000);
    let near = square(0.0, 0.0, 64.0, 48.0, 0.1, rig.lit(1.0, 3), rig.lit(0.0, 1));
    let mut two = glass_corners.clone();
    two.extend_from_slice(&near);
    let played = rig.run(&[], &[second, Part { mix: Mix::Add, ..glass }], &two, &ix);
    c.check("glass behind a solid square", played.is_ok(), format!("{:?}", played));
    c.near("hidden glass adds nothing", rig.px(20, 20), 0x8033_66CC, 1);
    rig.clear(0xFF10_1010);
    let played = rig.run(&[], &[Part { mix: Mix::AddOver, ..glass }], &glass_corners, &ix);
    c.check("light added by its opacity", played.is_ok(), format!("{:?}", played));
    c.near("is half of it added", rig.px(20, 20), 0xFF2A_4376, 3);

    // A shadow: black laid over by its darkness, each pixel once; the top byte gone.
    rig.clear(0xFFC8_C8C8);
    let s1 = square(8.0, 8.0, 40.0, 40.0, 0.5, rig.lit(1.0, 2), rig.lit(0.0, 1));
    let s2 = square(24.0, 24.0, 56.0, 44.0, 0.5, rig.lit(1.0, 2), rig.lit(0.0, 1));
    let mut two = s1.clone();
    two.extend_from_slice(&s2);
    let shade = |mark: u8, base: u32| Part { mix: Mix::Shade, depth: Depth::Nearer, mark, ..solid(WHITE, 0, 6, base) };
    let played = rig.run(&[], &[shade(1, 0), shade(1, 4)], &two, &ix);
    c.check("two overlapping shadow pieces", played.is_ok(), format!("{:?}", played));
    c.near("a shadow halves what's there, top byte 0", rig.px(12, 12), 0x0064_6464, 2);
    c.near("where both pieces fall: darkened once", rig.px(30, 30), 0x0064_6464, 2);
    c.near("the second piece alone", rig.px(50, 40), 0x0064_6464, 2);
    c.check("no shadow elsewhere", rig.px(60, 4) == 0xFFC8_C8C8, format!("{:#x}", rig.px(60, 4)));
    // Another shadow (another number) darkens again.
    let played = rig.run(&[], &[shade(2, 0)], &two, &ix);
    c.check("a second shadow", played.is_ok(), format!("{:?}", played));
    c.near("a second shadow darkens again", rig.px(12, 12), 0x0032_3232, 2);
    c.near("but not where it doesn't fall", rig.px(50, 40), 0x0064_6464, 2);
    // A shadow under something nearer doesn't fall on it.
    rig.clear(0xFFC8_C8C8);
    let mut two = near.clone();
    two.extend_from_slice(&s1);
    let played = rig.run(&[], &[solid(WHITE, 0, 6, 0), shade(1, 4)], &two, &ix);
    c.check("a shadow under a nearer thing", played.is_ok(), format!("{:?}", played));
    c.near("isn't seen on it", rig.px(12, 12), 0x8033_66CC, 2);
    // A shadow exactly as far as what's there isn't seen (only where it's nearer).
    rig.clear(0xFFC8_C8C8);
    let table = square(0.0, 0.0, 64.0, 48.0, 0.5, rig.lit(1.0, 3), rig.lit(0.0, 1));
    let mut two = table.clone();
    two.extend_from_slice(&s1);
    let played = rig.run(&[], &[solid(WHITE, 0, 6, 0), shade(1, 4)], &two, &ix);
    c.check("a shadow as far as the table", played.is_ok(), format!("{:?}", played));
    c.near("isn't seen", rig.px(12, 12), 0x8033_66CC, 2);
    // A label as far as the table is.
    rig.clear(0xFFC8_C8C8);
    let label = Part { mix: Mix::Over, depth: Depth::Seen, ..solid(WHITE, 0, 6, 4) };
    let mut two = table.clone();
    two.extend_from_slice(&square(8.0, 8.0, 40.0, 40.0, 0.5, rig.lit(1.0, 2), rig.lit(0.0, 1)));
    let played = rig.run(&[], &[solid(WHITE, 0, 6, 0), label], &two, &ix);
    c.check("a label as far as the table", played.is_ok(), format!("{:?}", played));
    c.near("is seen (black at half over it)", rig.px(12, 12), 0x801A_3366, 2);

    // Depth: nearer over farther whatever the order.
    for order in 0..2 {
        rig.clear(0xFF00_0000);
        let a = square(0.0, 0.0, 64.0, 48.0, 0.7, rig.lit(1.0, 0), rig.lit(0.0, 1));
        let b = square(16.0, 16.0, 48.0, 32.0, 0.3, rig.lit(1.0, 3), rig.lit(0.0, 1));
        let mut two = a.clone();
        two.extend_from_slice(&b);
        let (pa, pb) = (solid(WHITE, 0, 6, 0), solid(WHITE, 0, 6, 4));
        let played = rig.run(&[], &if order == 0 { [pa, pb] } else { [pb, pa] }, &two, &ix);
        c.check("two squares at different depths", played.is_ok(), format!("{:?}", played));
        c.near("the nearer one is seen", rig.px(32, 24), 0x8033_66CC, 2);
        c.near("the farther one beside it", rig.px(4, 4), 0xBFFF_8040, 2);
    }

    // Perspective: the picture's place divided through. Left edge near (q = 1), right edge
    // twice as far (q = 0.5), as the render engine's own start-up test has it.
    rig.clear(0xFF00_0000);
    let l = rig.lit(1.0, 1);
    let cn = |x: f32, y: f32, s: f32, t: f32, q: f32| [x, y, 0.5, s * q, t * q, q, l[0] * q, l[1] * q, q, 0.0, 0.0, q];
    let slanted = [cn(0.0, 0.0, 0.0, 0.0, 1.0), cn(64.0, 0.0, 1.0, 0.0, 0.5), cn(64.0, 48.0, 1.0, 1.0, 0.5), cn(0.0, 48.0, 0.0, 1.0, 1.0)].concat();
    let played = rig.run(&[pic], &[Part { filter: Filter::Nearest, ..solid(0, 0, 6, 0) }], &slanted, &ix);
    c.check("a square in perspective", played.is_ok(), format!("{:?}", played));
    let s_at = |x: f32| (x / 64.0 * 0.5) / (1.0 - x / 64.0 * 0.5);
    for x in [4u32, 20, 30, 40, 50, 60] {
        let want = QUARTERS[if s_at(x as f32 + 0.5) >= 0.5 { 1 } else { 0 }];
        c.near("the picture in perspective", rig.px(x, 10), want, 2);
    }

    // A picture that repeats.
    rig.clear(0xFF00_0000);
    let cn = |x: f32, y: f32, s: f32, t: f32| [x, y, 0.5, s, t, 1.0, l[0], l[1], 1.0, 0.0, 0.0, 1.0];
    let twice = [cn(0.0, 0.0, 0.0, 0.0), cn(64.0, 0.0, 2.0, 0.0), cn(64.0, 48.0, 2.0, 2.0), cn(0.0, 48.0, 0.0, 2.0)].concat();
    let played = rig.run(&[pic], &[Part { filter: Filter::LinearRepeat, ..solid(0, 0, 6, 0) }], &twice, &ix);
    c.check("a picture twice across", played.is_ok(), format!("{:?}", played));
    c.near("its first quarter again in the second half", rig.px(40, 6), QUARTERS[0], 2);
    c.near("and its second after it", rig.px(56, 6), QUARTERS[1], 2);

    // Many pictures and many shadows' numbers in one job: every binding table still lies
    // where the chip can be told of it (in the first 64 KiB of the states; the player
    // refuses one beyond).
    rig.clear(0xFF00_0000);
    let many: Vec<Surf> = (0..250u32).map(|k| {
        let s = Surf { gtt: rig.mem.take(16), w: 2, h: 2, pitch: 8, format: Format::Bgra };
        rig.mem.words(s.gtt, 4).fill(0xFF00_0000 | k << 8 | 0x40);
        s
    }).collect();
    let lots: Vec<Part> = (0..250u32).map(|k| Part { mark: (k % 255 + 1) as u8, depth: Depth::Seen, ..solid(k, 0, 6, 0) }).collect();
    let played = rig.run(&many, &lots, &corners, &ix);
    c.check("250 pictures and shadows' numbers in one job", played.as_ref().is_ok_and(|p| p.draws == 250), format!("{:?}", played));
    // (Picture 249 is 0x00F940; times orange at half light: a quarter of its green, an eighth of its blue.)
    c.near("the last of them is what shows", rig.px(12, 12), 0xBF00_3E08, 3);

    // What is refused: by the player (a corner or a number beyond the buffers), and before
    // that by the check of what an app sends.
    let bad = Part { base: 100, ..solid(WHITE, 0, 6, 0) };
    c.check("corners beyond the buffer are refused", rig.run(&[], &[bad], &corners, &ix).is_err(), String::new());
    let bad = Part { first: 3, ..solid(WHITE, 0, 6, 0) };
    c.check("numbers beyond the buffer are refused", rig.run(&[], &[bad], &corners, &ix).is_err(), String::new());
    use stagechip::how;
    let none = &mut |_: u32| None;
    let good = [0, how::COPY | how::SOLID, 0, 0, 6, 0, 0, 0];
    c.check("an app's part is taken", parts(&good, 4, &ix, 7, none).is_ok_and(|l| l.len() == 1 && l[0].len() == 1 && l[0][0] == Part { filter: Filter::Nearest, ..solid(WHITE, 0, 6, 0) }), String::new());
    for (what, bad) in [
        ("a corner that isn't there", [0, 0, 0, 0, 6, 1, 0, 0]),
        ("numbers that aren't there", [0, 0, 0, 3, 6, 0, 0, 0]),
        ("numbers that aren't threes", [0, 0, 0, 0, 5, 0, 0, 0]),
        ("a picture that wasn't given", [7, 0, 0, 0, 6, 0, 0, 0]),
        ("an unknown way to mix", [0, 9 << 4, 0, 0, 6, 0, 0, 0]),
        ("an unknown use of depth", [0, 7 << 8, 0, 0, 6, 0, 0, 0]),
        ("an unknown bit", [0, 1 << 20, 0, 0, 6, 0, 0, 0]),
        ("a shadow's number over 255", [0, how::SHADE, 256, 0, 6, 0, 0, 0]),
        ("a place too far along to count", [0, 0, 0, u32::MAX, 6, 0, 0, 0]),
    ] {
        c.check(&format!("an app's part with {} is refused", what), parts(&bad, 4, &ix, 7, none).is_err(), String::new());
    }
    // What a chip doesn't do here isn't asked of it: a shadow's number, a hole test.
    let (shadow, hole) = ([0, how::SHADE | how::NEARER, 1, 0, 6, 0, 0, 0], [0, how::COPY | how::SOLID | how::CUTOUT, 0, 0, 6, 0, 0, 0]);
    use stagechip::can as does;
    c.check("a shadow is refused of a chip without marks", parts(&shadow, 4, &ix, does::SCENES | does::HOLES, none).is_err() && parts(&shadow, 4, &ix, does::SCENES | does::MARKS, none).is_ok(), String::new());
    c.check("a hole test is refused of a chip without it", parts(&hole, 4, &ix, does::SCENES | does::MARKS, none).is_err() && parts(&hole, 4, &ix, does::SCENES | does::HOLES, none).is_ok(), String::new());
    // Without marks the chip is given no stencil buffer, and a scene without shadows is
    // drawn as ever; a shadow's draw is then one the chip wouldn't take.
    rig.with_marks.set(false);
    rig.clear(0xFF00_0000);
    let played = rig.run(&[pic], &[solid(0, 0, 6, 0)], &corners, &ix);
    c.check("a scene with no stencil buffer", played.is_ok() && apart(rig.px(12, 12), 0xBF60_2008) <= 3, format!("{:?}", played));
    c.check("a shadow with no stencil buffer is refused by the player", rig.run(&[], &[shade(1, 0)], &s1, &ix).is_err(), String::new());
    rig.with_marks.set(true);
    let two_lists = [good, [0, how::BEHIND, 0, 0, 0, 0, 0, 0], good].concat();
    c.check("\"everything so far is behind\" ends a list", parts(&two_lists, 4, &ix, 7, none).is_ok_and(|l| l.len() == 2 && l[0].len() == 1 && l[1].len() == 1), String::new());
    c.check("a place off the chip's sheet is brought onto it", safe_place(f32::NAN, 1.0e30, -3.0) == [0.0, 16000.0, 0.0] && safe_place(12.5, -7.0, 0.25) == [12.5, -7.0, 0.25], String::new());
}

// ---- the pretend chip behind the stage's four calls ------------------------------------------

/// What stands in for the chip: a rig of the stage's size, the pictures given, and what was
/// asked of it.
pub struct Pretend {
    rig: Option<Rig>,
    pictures: HashMap<u32, Surf>,
    mem: std::sync::Arc<Arena>,
    pub can: u32,
    pub jobs: u32,
    pub up: u32,
    pub down: u32,
    pub pictures_given: u32,
    pub played: Played,
    pub errors: Vec<String>,
}

pub static PRETEND: Mutex<Option<Pretend>> = Mutex::new(None);

pub fn pretend(can: u32) {
    *PRETEND.lock().unwrap() = Some(Pretend { rig: None, pictures: HashMap::new(), mem: std::sync::Arc::new(Arena::new()), can, jobs: 0, up: 0, down: 0, pictures_given: 0, played: Played::default(), errors: Vec::new() });
    stagechip::set_hooks(&HOOKS);
}

static HOOKS: stagechip::Hooks = stagechip::Hooks { can, picture, forget, scene: job };

fn can() -> u32 {
    PRETEND.lock().unwrap().as_ref().map_or(0, |p| p.can)
}

fn picture(id: u32, w: usize, h: usize, px: &[u32]) -> bool {
    let mut g = PRETEND.lock().unwrap();
    let Some(p) = g.as_mut() else { return false };
    if id == 0 || px.len() != w * h {
        return false;
    }
    // (The pretend chip's memory is never given back: a new block each time.)
    let s = Surf { gtt: p.mem.take(w * h * 4), w: w as u32, h: h as u32, pitch: w as u32 * 4, format: Format::Bgra };
    p.mem.words(s.gtt, w * h).copy_from_slice(px);
    p.pictures.insert(id, s);
    p.pictures_given += 1;
    true
}

fn forget(id: u32) {
    if let Some(p) = PRETEND.lock().unwrap().as_mut() {
        p.pictures.remove(&id);
    }
}

#[allow(clippy::too_many_arguments)]
fn job(w: usize, h: usize, flags: u32, colour: &mut [u32], depth: &mut [f32], light: &[u32], corners: &[f32], indices: &[u32], words: &[u32]) -> bool {
    use stagechip::flag;
    let mut g = PRETEND.lock().unwrap();
    let Some(p) = g.as_mut() else { return false };
    if colour.len() != w * h || depth.len() != w * h || light.len() != stagechip::LIGHT_W * stagechip::LIGHT_ROWS || corners.len() % CORNER != 0 {
        p.errors.push(String::from("a job whose sizes don't fit"));
        return false;
    }
    if p.rig.as_ref().is_none_or(|r| r.w as usize != w || r.h as usize != h) {
        p.rig = Some(Rig::new_in(p.mem.clone(), w as u32, h as u32, stagechip::LIGHT_ROWS as u32));
    }
    p.jobs += 1;
    // The scene's pictures, each once, in the order first used.
    let mut list: Vec<Surf> = Vec::new();
    let mut ids: Vec<u32> = Vec::new();
    let pictures = &p.pictures;
    let can = p.can;
    let lists = parts(words, corners.len() / CORNER, indices, can, &mut |id| {
        if let Some(k) = ids.iter().position(|&i| i == id) {
            return Some(k as u32);
        }
        list.push(*pictures.get(&id)?);
        ids.push(id);
        Some(ids.len() as u32 - 1)
    });
    let lists = match lists {
        Ok(l) => l,
        Err(e) => {
            p.errors.push(String::from(e));
            return false;
        }
    };
    let rig = p.rig.as_ref().unwrap();
    rig.with_marks.set(can & stagechip::can::MARKS != 0);
    // SAFETY: floats as their bits.
    let depth_bits = unsafe { std::slice::from_raw_parts_mut(depth.as_mut_ptr() as *mut u32, depth.len()) };
    if flags & flag::COLOUR_UP != 0 {
        rig.colour().copy_from_slice(colour);
        p.up += 1;
    }
    if flags & flag::DEPTH_CLEAR != 0 {
        rig.depth_far();
    } else if flags & flag::DEPTH_UP != 0 {
        rig.depth_in(depth_bits);
        p.up += 1;
    }
    if flags & flag::MARKS_CLEAR != 0 {
        rig.marks_none();
    }
    rig.mem.words(rig.light.gtt, light.len()).copy_from_slice(light);
    let safe: Vec<f32> = corners.chunks_exact(CORNER).flat_map(|c| {
        let at = safe_place(c[0], c[1], c[2]);
        [at[0], at[1], at[2], c[3], c[4], c[5], c[6], c[7], c[8], c[9], c[10], c[11]]
    }).collect();
    for (k, draws) in lists.iter().enumerate() {
        if k > 0 {
            rig.depth_far();
        }
        if draws.is_empty() {
            continue;
        }
        match rig.run(&list, draws, &safe, indices) {
            Ok(played) => {
                p.played.commands += played.commands;
                p.played.draws += played.draws;
                p.played.triangles += played.triangles;
                p.played.pixels += played.pixels;
            }
            Err(e) => {
                p.errors.push(e);
                return false;
            }
        }
    }
    if flags & flag::COLOUR_DOWN != 0 {
        colour.copy_from_slice(rig.colour());
        p.down += 1;
    }
    if flags & flag::DEPTH_DOWN != 0 {
        rig.depth_out(depth_bits);
        p.down += 1;
    }
    true
}

/// How far two pictures are apart: the mean difference of a colour part (of 255), and the
/// share of pixels where a part differs by more than `by`.
pub fn differ(a: &[u32], b: &[u32], by: u32) -> (f64, f64) {
    let (mut sum, mut over) = (0u64, 0usize);
    for (x, y) in a.iter().zip(b) {
        let mut worst = 0;
        for k in 0..3 {
            let d = ((x >> (8 * k)) & 255).abs_diff((y >> (8 * k)) & 255);
            sum += d as u64;
            worst = worst.max(d);
        }
        over += (worst > by) as usize;
    }
    (sum as f64 / (a.len() * 3) as f64, over as f64 / a.len() as f64)
}

/// A scene with everything the chip is given, and some it isn't.
struct Things {
    floor: g3d::mesh::Mesh,
    blocks: g3d::mesh::Mesh,
    block: g3d::mesh::Mesh,
    ball: g3d::mesh::Mesh,
    card: g3d::mesh::Mesh,
    label: g3d::mesh::Mesh,
    wood: g3d::Texture,
    face: g3d::Texture,
    holes: g3d::Texture,
    far: g3d::Texture,
}

impl Things {
    fn new() -> Things {
        use g3d::stage::{self, Batch};
        let checks = |a: u32, b: u32| (0..64 * 64).map(|i| if ((i % 64) / 8 + (i / 64) / 8) % 2 == 0 { a } else { b }).collect::<Vec<u32>>();
        let mut blocks = Batch::default();
        let block = stage::block(0.9, 0.9, 0.6, 0.08);
        for i in 0..60 {
            let (x, y) = ((i % 10) as f32 - 4.5, (i / 10) as f32 - 2.5);
            blocks.add(&block, &Mat4::translate([x * 1.3, y * 1.1, if (i * 7) % 11 == 0 { 0.5 } else { 0.0 }]));
        }
        // A picture with holes: a ring.
        let holes = (0..32 * 32).map(|i| {
            let (x, y) = ((i % 32) as f32 - 15.5, (i / 32) as f32 - 15.5);
            let r = (x * x + y * y).sqrt();
            if r > 14.0 || r < 6.0 { 0 } else { 0xFFE0_B040 }
        }).collect();
        Things {
            floor: stage::plate(16.0, 10.0),
            blocks: blocks.mesh,
            block,
            ball: g3d::mesh::Mesh::sphere(16, 32),
            card: stage::plate(2.0, 3.0),
            label: stage::plate(2.4, 1.2),
            wood: g3d::Texture::new(64, 64, checks(0xFFD8_C8A8, 0xFF8A_6A48)),
            face: g3d::Texture::new(64, 64, checks(0xFFFF_FFFF, 0xFF30_60C0)),
            holes: g3d::Texture::new(32, 32, holes),
            far: g3d::Texture::new(64, 64, checks(0xFF60_9050, 0xFF40_7038)).with_mips(),
        }
    }
}

use g3d::math::Mat4;

/// What a scene has besides solid plain things.
#[derive(Clone, Copy, PartialEq, Debug)]
enum With {
    Solids,
    Shadows,
    Glass,
    Labels,
    Holes,
    TwoSided,
    Behind,
    /// And things only the processor draws, between the chip's.
    Chrome,
    Mips,
    Everything,
}

fn draw(st: &mut g3d::stage::Stage, t: &Things, with: With, w: usize, h: usize, key: u64) {
    use g3d::stage::Look;
    let all = with == With::Everything;
    st.begin(w, h, key);
    st.restless();
    st.backdrop(0xFF34_3C4A, 0xFF18_1C24);
    st.look_down([0.0, 0.0, 0.0], 7.5, 5.0, 1.4, 0.55, 0.6, 0.95);
    if with == With::Mips || all {
        st.put(&t.floor, &Mat4::IDENTITY, &Look::with(&t.far).tiled());
    } else {
        st.put(&t.floor, &Mat4::IDENTITY, &Look::with(&t.wood));
    }
    if with == With::Behind {
        st.behind();
    }
    st.put(&t.blocks, &Mat4::IDENTITY, &Look::plain(0xFF4A_78C0).shiny(0.4));
    if with == With::Shadows || all {
        st.shadows(&[&t.blocks], 0.004, 0.36);
    }
    for b in 0..4 {
        let m = Mat4::translate([b as f32 * 3.0 - 4.5, -3.6 + (b % 2) as f32 * 7.0, 1.2]).mul(&Mat4::scale([0.8, 0.8, 0.8]));
        let look = if (with == With::Chrome || all) && b == 1 { Look::plain(0xFFD0_D4DC).chrome(0.8) } else { Look::plain(0xFFC8_4040).shiny(0.8) };
        st.put(&t.ball, &m, &look);
        if with == With::Shadows || all {
            st.shadow(&t.ball, &m, 0.004, 0.3);
        }
    }
    st.put(&t.block, &Mat4::translate([0.0, 4.2, 0.0]).mul(&Mat4::scale([2.0, 1.0, 1.5])), &Look::with(&t.face).shiny(0.2));
    if with == With::Holes || all {
        st.put(&t.card, &Mat4::translate([-6.0, 0.0, 1.5]), &Look::with(&t.holes));
    }
    if with == With::TwoSided || all {
        st.put(&t.card, &Mat4::translate([6.0, 0.5, 2.0]).mul(&Mat4::rotate_x(2.2)), &Look::plain(0xFF50_B070).two_sided());
        st.put(&t.card, &Mat4::translate([3.0, 0.5, 2.0]).mul(&Mat4::rotate_x(0.6)), &Look::with(&t.face).two_sided());
    }
    if with == With::Labels || all {
        st.decal(&t.label, &Mat4::translate([0.0, -4.0, 0.01]), &Look::with(&t.face).clear(0.8));
        st.decal(&t.label, &Mat4::translate([-4.0, -4.0, 0.01]), &Look::plain(0xFFFF_E0A0).glowing(1.0).clear(0.5));
    }
    if with == With::Glass || all {
        st.put(&t.block, &Mat4::translate([2.0, -1.0, 1.0]).mul(&Mat4::scale([3.0, 2.0, 2.0])), &Look::plain(0xFF90_D0F0).clear(0.4).shiny(0.6));
        st.put(&t.card, &Mat4::translate([-2.5, 1.0, 2.4]), &Look::with(&t.face).clear(0.6));
    }
    st.end();
}

/// Whole scenes drawn by the processor and through the pretend chip, and the pictures
/// compared. `out`: the pictures written there (`<out>-<scene>-{chip,cpu}.ppm`).
pub fn scenes(c: &mut Checks, out: Option<&str>) {
    use g3d::stage::{Quality, Stage};
    let t = Things::new();
    let (w, h) = (480usize, 320usize);
    let picture = |st: &mut Stage, with: With, chip: bool, q: Quality| -> Vec<u32> {
        st.use_chip = chip;
        st.quality = q;
        st.auto_quality = false;
        draw(st, &t, with, w, h, 1);
        st.pixels().to_vec()
    };
    let taken = |f: &dyn Fn(&Pretend) -> u32| PRETEND.lock().unwrap().as_ref().map_or(0, f);
    let errors = || PRETEND.lock().unwrap().as_mut().map(|p| std::mem::take(&mut p.errors)).unwrap_or_default();
    pretend(stagechip::can::SCENES | stagechip::can::MARKS | stagechip::can::HOLES);
    // Each kind of thing, plain: the chip's picture is the processor's but for edges (the
    // processor's own way with a pixel half covered differs by rounding) and the last bit
    // of a colour. What comes back from the chip is part of what's checked: the picture once,
    // at the end; with something only the processor draws in the middle (chrome), the picture
    // and its depths before that too.
    for (with, back) in [(With::Solids, 1), (With::Shadows, 1), (With::Glass, 1), (With::Labels, 1), (With::Holes, 1), (With::TwoSided, 1), (With::Behind, 1), (With::Chrome, 3), (With::Mips, 1), (With::Everything, 3)] {
        let cpu = picture(&mut Stage::new(), with, false, Quality::PLAIN);
        let (jobs, down, up) = (taken(&|p| p.jobs), taken(&|p| p.down), taken(&|p| p.up));
        let mut st = Stage::new();
        let chip = picture(&mut st, with, true, Quality::PLAIN);
        let (jobs, down, up) = (taken(&|p| p.jobs) - jobs, taken(&|p| p.down) - down, taken(&|p| p.up) - up);
        let e = errors();
        c.check(&format!("{:?}: the chip's commands are carried out", with), e.is_empty() && jobs > 0, format!("{:?}", e));
        let (mean, over) = differ(&cpu, &chip, 24);
        c.check(&format!("{:?}: the chip's picture is the processor's", with), mean < 0.6 && over < 0.012, format!("mean difference {:.3} of 255, {:.2}% of pixels over 24", mean, over * 100.0));
        c.check(&format!("{:?}: {} copied back from the chip (pictures and depths)", with, back), down == back, format!("{} jobs, {} copied back, {} copied to it", jobs, down, up));
        if let Some(path) = out {
            let stem = path.trim_end_matches(".ppm");
            crate::write_ppm(&format!("{}-{:?}-chip.ppm", stem, with), w, h, &chip);
            crate::write_ppm(&format!("{}-{:?}-cpu.ppm", stem, with), w, h, &cpu);
        }
        if std::env::var("CHIP_SAY").is_ok() {
            println!("  {:?}: mean {:.3}, over 24: {:.2}%; {} jobs, back {}, sent {}", with, mean, over * 100.0, jobs, down, up);
        }
    }
    // With the lamp's shadows and contact shading, which the processor works out from what
    // the chip drew (its depths, and the lamp's share of the light in each pixel's top byte).
    for q in [Quality { samples: 1, shadows: true, contact: false }, Quality { samples: 1, shadows: true, contact: true }] {
        let cpu = picture(&mut Stage::new(), With::Everything, false, q);
        let chip = picture(&mut Stage::new(), With::Everything, true, q);
        let e = errors();
        let (mean, over) = differ(&cpu, &chip, 24);
        c.check("everything, with the lamp's shadows: the chip's picture is the processor's", e.is_empty() && mean < 0.9 && over < 0.02, format!("mean {:.3}, {:.2}% over 24, contact {}; {:?}", mean, over * 100.0, q.contact, e));
        if let Some(path) = out {
            crate::write_ppm(&format!("{}-shadows{}-chip.ppm", path.trim_end_matches(".ppm"), q.contact as u32), w, h, &chip);
            crate::write_ppm(&format!("{}-shadows{}-cpu.ppm", path.trim_end_matches(".ppm"), q.contact as u32), w, h, &cpu);
        }
    }
    // A picture is given to the chip once, and again only when it has changed.
    let mut st = Stage::new();
    let given = taken(&|p| p.pictures_given);
    picture(&mut st, With::Solids, true, Quality::PLAIN);
    let first = taken(&|p| p.pictures_given) - given;
    picture(&mut st, With::Solids, true, Quality::PLAIN);
    c.check("pictures are given to the chip once", first == 2 && taken(&|p| p.pictures_given) - given == 2, format!("{} then {}", first, taken(&|p| p.pictures_given) - given));
    // The kept part of a picture (the things that stay), then moving things over it.
    let kept = |chip: bool| -> Vec<u32> {
        use g3d::stage::Look;
        let mut st = Stage::new();
        (st.use_chip, st.quality, st.auto_quality) = (chip, Quality::PLAIN, false);
        for k in 0..3 {
            if !st.from_kept() {
                st.begin(w, h, 7);
                st.restless();
                st.backdrop(0xFF34_3C4A, 0xFF18_1C24);
                st.look_down([0.0, 0.0, 0.0], 7.5, 5.0, 1.4, 0.55, 0.6, 0.95);
                st.put(&t.floor, &Mat4::IDENTITY, &Look::with(&t.wood));
                st.put(&t.blocks, &Mat4::IDENTITY, &Look::plain(0xFF4A_78C0).shiny(0.4));
                st.keep();
            }
            st.put(&t.ball, &Mat4::translate([k as f32 * 2.0 - 2.0, 0.0, 1.4]), &Look::plain(0xFFC8_4040).shiny(0.8));
            st.end();
        }
        st.pixels().to_vec()
    };
    let (cpu, chip) = (kept(false), kept(true));
    let (mean, over) = differ(&cpu, &chip, 24);
    c.check("moving things over a kept picture: the chip's is the processor's", errors().is_empty() && mean < 0.6 && over < 0.012, format!("mean {:.3}, {:.2}% over 24", mean, over * 100.0));
    // A chip that can't leave holes out: the processor draws the things with holes.
    pretend(stagechip::can::SCENES | stagechip::can::MARKS);
    let cpu = picture(&mut Stage::new(), With::Holes, false, Quality::PLAIN);
    let chip = picture(&mut Stage::new(), With::Holes, true, Quality::PLAIN);
    let (mean, over) = differ(&cpu, &chip, 24);
    // (The picture and its depths come back once, for the ring the processor draws last.)
    c.check("without a hole test, the processor draws what has holes", errors().is_empty() && mean < 0.6 && over < 0.012 && taken(&|p| p.down) == 2, format!("mean {:.3}, {:.2}% over 24, {} copied back", mean, over * 100.0, taken(&|p| p.down)));
    // A chip that keeps no marks: the processor does the table's shadows, the chip the rest.
    pretend(stagechip::can::SCENES | stagechip::can::HOLES);
    let cpu = picture(&mut Stage::new(), With::Shadows, false, Quality::PLAIN);
    let chip = picture(&mut Stage::new(), With::Shadows, true, Quality::PLAIN);
    let (mean, over) = differ(&cpu, &chip, 24);
    c.check("without marks, the processor shades the table", errors().is_empty() && mean < 0.6 && over < 0.012 && taken(&|p| p.down) > 2, format!("mean {:.3}, {:.2}% over 24, brought back {} times", mean, over * 100.0, taken(&|p| p.down)));
    // A chip that stops half-way: the picture is drawn again by the processor, as it was.
    pretend(stagechip::can::SCENES | stagechip::can::MARKS | stagechip::can::HOLES);
    let cpu = picture(&mut Stage::new(), With::Everything, false, Quality::PLAIN);
    let mut st = Stage::new();
    picture(&mut st, With::Solids, true, Quality::PLAIN);
    PRETEND.lock().unwrap().as_mut().unwrap().pictures.clear();
    (st.use_chip, st.quality, st.auto_quality) = (true, Quality::PLAIN, false);
    draw(&mut st, &t, With::Everything, w, h, 2);
    let stopped = !errors().is_empty() && !st.finished(w, h, 2);
    draw(&mut st, &t, With::Everything, w, h, 2);
    let (mean, over) = differ(&cpu, st.pixels(), 2);
    c.check("a chip that stops: the picture is drawn again by the processor", stopped && mean < 0.01 && over < 0.0001, format!("noticed {}; mean {:.3}, {:.2}% over 2", stopped, mean, over * 100.0));
    // No chip: nothing is asked of it.
    *PRETEND.lock().unwrap() = None;
    let again = picture(&mut Stage::new(), With::Everything, true, Quality::PLAIN);
    c.check("no chip: the processor's picture as ever", again == cpu, String::new());
}
