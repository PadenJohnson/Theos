//! What a Bravo program draws on (the `graphics` sub-language): a picture, and drawing that
//! is safe whatever it's asked for.
//!
//! Theos's own drawing (`gfx.rs`) trusts who calls it: it works over the whole box a shape
//! fits in, and a line a million dots long would have it ask for a gigabyte to think in. A
//! program is anybody's, so everything here is cut to the paper first and costs no more than
//! the part of the paper it covers: a shape is filled a row at a time, each row from where
//! the shape says it starts to where it says it ends, with soft edges from looking at four
//! fine rows in each row of dots.
//!
//! A program counts in dots, and a dot is one of the screen's pixels at the usual size of
//! things. Where Settings > Size makes everything larger, a dot is a pixel and a half, or
//! two: the paper's picture is then made that much bigger, and everything is drawn on it at
//! the screen's own pixels (shapes, letters and pictures alike), so a program's window is as
//! sharp as the rest of the screen and the program never knows.

use alloc::vec;
use alloc::vec::Vec;

use crate::gfx::Canvas;

/// Nothing is drawn further from the paper than this (and no shape is bigger).
const FAR: f64 = 30_000.0;

pub struct Paper {
    /// The picture: the paper's dots, each as many of the screen's pixels as `scale` says.
    pub canvas: Canvas,
    /// How wide and how tall the paper is in the program's dots, and how many pixels a dot
    /// is, in halves (2: one, the usual; 3: one and a half; 4: two).
    dots: (usize, usize),
    scale: u32,
    pub ink: u32,
    pub pen: f64,
    pub letters: u16,
    /// Words are written in bold letters.
    pub bold: bool,
    /// How much of each dot of the row being filled is covered.
    row: Vec<f32>,
    /// Dots drawn since this was last asked (`take_drawn`), for sharing the time out.
    drawn: usize,
    /// A world in space as it drew itself, a pixel a dot, before it's made as big as the
    /// picture (kept from one frame to the next).
    small: Vec<u32>,
}

/// A picture this big or bigger (pixels) is made a pixel a dot whatever the screen's size
/// of things, and enlarged when it's shown: it would take too much memory otherwise.
const SHARP_MOST: usize = 8_000_000;

/// A picture of a paper's kind (dots with nothing see-through about them: their top byte
/// is nothing) made another size, smoothly. (The shared resize reads the top byte as how
/// solid a pixel is, so it's handed solid ones.)
pub fn resized(px: &[u32], w: usize, h: usize, wide: usize, tall: usize) -> Vec<u32> {
    let solid: Vec<u32> = px.iter().map(|p| p | 0xFF00_0000).collect();
    let mut out = crate::math::resize::resize(&solid, w, h, wide, tall, crate::math::resize::Filter::Linear);
    out.iter_mut().for_each(|p| *p &= 0xFF_FFFF);
    out
}

fn near(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-FAR, FAR)
    } else {
        0.0
    }
}

impl Paper {
    /// A paper `w` by `h` dots, white, for a screen where a dot is `scale` halves of a
    /// pixel (`theos_app::scale`).
    pub fn new(w: usize, h: usize, scale: u32) -> Paper {
        let mut scale = scale.clamp(2, 8);
        let pixels = |scale: u32| ((w * scale as usize + 1) / 2, (h * scale as usize + 1) / 2);
        if pixels(scale).0 * pixels(scale).1 > SHARP_MOST {
            scale = 2;
        }
        let (pw, ph) = pixels(scale);
        let mut canvas = Canvas::new(pw, ph);
        canvas.fill_rect(0, 0, pw as i32, ph as i32, 0xFF_FFFF);
        Paper { canvas, dots: (w, h), scale, ink: 0, pen: 2.0, letters: 18, bold: false, row: vec![0.0; pw + 1], drawn: 0, small: Vec::new() }
    }

    /// How wide and how tall it is, in the program's dots.
    pub fn size(&self) -> (usize, usize) {
        self.dots
    }

    /// How many of its picture's pixels a dot is, in halves (2: one).
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// The same as a number to multiply by (1 at the usual size, where every sum below
    /// comes out exactly as it did before there was a scale).
    fn k(&self) -> f64 {
        self.scale as f64 / 2.0
    }

    /// How many dots have been drawn since this was last asked.
    pub fn take_drawn(&mut self) -> usize {
        core::mem::take(&mut self.drawn)
    }

    pub fn background(&mut self, colour: u32) {
        let (w, h) = (self.canvas.w, self.canvas.h);
        self.canvas.fill_rect(0, 0, w as i32, h as i32, colour);
        self.drawn += w * h;
    }

    /// A shape filled with the ink: for each fine row between `top` and `bottom`, `spans`
    /// says where the shape starts and ends on it (up to two stretches; how many it gave).
    /// The shape is in the program's dots; the rows filled are the picture's own.
    fn fill(&mut self, top: f64, bottom: f64, spans: impl Fn(f64, &mut [(f64, f64); 2]) -> usize) {
        let k = self.k();
        let (w, h) = (self.canvas.w, self.canvas.h);
        let y0 = (real::floor(top * k) as i64).clamp(0, h as i64);
        let y1 = (real::ceil(bottom * k) as i64).clamp(0, h as i64);
        let ink = self.ink;
        for y in y0..y1 {
            let (mut first, mut last) = (w, 0usize);
            for fine in 0..4 {
                let mut out = [(0.0, 0.0); 2];
                let n = spans((y as f64 + (fine as f64 + 0.5) / 4.0) / k, &mut out);
                for &(a, b) in out.iter().take(n) {
                    let (a, b) = ((a * k).max(0.0), (b * k).min(w as f64));
                    if b <= a {
                        continue;
                    }
                    let (ia, ib) = (a as usize, (b as usize).min(w - 1));
                    first = first.min(ia);
                    last = last.max(ib);
                    if ia == ib {
                        self.row[ia] += (b - a) as f32 * 0.25;
                    } else {
                        // The two ends by how much of their dot is inside; all between whole.
                        self.row[ia] += (ia as f64 + 1.0 - a) as f32 * 0.25;
                        self.row[ib] += (b - ib as f64) as f32 * 0.25;
                        for cover in &mut self.row[ia + 1..ib] {
                            *cover += 0.25;
                        }
                    }
                }
            }
            if first > last {
                continue;
            }
            for x in first..=last {
                let cover = core::mem::take(&mut self.row[x]);
                if cover > 0.004 {
                    self.canvas.blend(x as i32, y as i32, ink, (cover.min(1.0) * 255.0) as u32);
                }
            }
            self.drawn += last - first + 1;
        }
    }

    /// A shape with straight sides and no dents, by its corners.
    fn corners(&mut self, p: &[(f64, f64)]) {
        let top = p.iter().map(|q| q.1).fold(f64::MAX, f64::min);
        let bottom = p.iter().map(|q| q.1).fold(f64::MIN, f64::max);
        self.fill(top, bottom, |y, out| {
            // Where the row crosses the sides: the shape is between the first and the last.
            let (mut a, mut b) = (f64::MAX, f64::MIN);
            for k in 0..p.len() {
                let ((x0, y0), (x1, y1)) = (p[k], p[(k + 1) % p.len()]);
                if (y0 <= y && y < y1) || (y1 <= y && y < y0) {
                    let x = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
                    a = a.min(x);
                    b = b.max(x);
                }
            }
            if a > b {
                return 0;
            }
            out[0] = (a, b);
            1
        });
    }

    fn disc(&mut self, cx: f64, cy: f64, r: f64, hollow: f64) {
        let (cx, cy, r) = (near(cx), near(cy), near(r).max(0.0));
        if r <= 0.0 {
            return;
        }
        let inner = (r - hollow).max(0.0);
        self.fill(cy - r, cy + r, |y, out| {
            let dy = y - cy;
            let reach = r * r - dy * dy;
            if reach <= 0.0 {
                return 0;
            }
            let half = real::sqrt(reach);
            let hole = inner * inner - dy * dy;
            if hollow > 0.0 && hole > 0.0 {
                // (A ring: the outside's stretch with the inside's taken out of its middle.)
                let gap = real::sqrt(hole);
                out[0] = (cx - half, cx - gap);
                out[1] = (cx + gap, cx + half);
                2
            } else {
                out[0] = (cx - half, cx + half);
                1
            }
        });
    }

    /// A filled circle.
    pub fn circle(&mut self, x: f64, y: f64, r: f64) {
        self.disc(x, y, r, 0.0);
    }

    /// A circle's line, as thick as the pen.
    pub fn ring(&mut self, x: f64, y: f64, r: f64) {
        let pen = self.pen;
        self.disc(x, y, near(r) + pen / 2.0, pen);
    }

    pub fn dot(&mut self, x: f64, y: f64) {
        let r = (self.pen / 2.0).max(0.6);
        self.disc(x, y, r, 0.0);
    }

    /// A line as thick as the pen, with rounded ends when it's thick enough to tell.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let (x0, y0, x1, y1) = (near(x0), near(y0), near(x1), near(y1));
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = real::sqrt(dx * dx + dy * dy);
        let half = self.pen / 2.0;
        if len < 0.01 {
            return self.disc(x0, y0, half.max(0.6), 0.0);
        }
        let (nx, ny) = (-dy / len * half, dx / len * half);
        self.corners(&[(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]);
        if half >= 1.5 {
            self.disc(x0, y0, half, 0.0);
            self.disc(x1, y1, half, 0.0);
        }
    }

    /// A filled box with its corners rounded (so far in, at the most half its shorter
    /// side).
    pub fn round_box(&mut self, x: f64, y: f64, wide: f64, tall: f64, corner: f64) {
        let (mut x, mut y, mut wide, mut tall) = (near(x), near(y), near(wide), near(tall));
        if wide < 0.0 {
            (x, wide) = (x + wide, -wide);
        }
        if tall < 0.0 {
            (y, tall) = (y + tall, -tall);
        }
        let r = near(corner).clamp(0.0, wide.min(tall) / 2.0);
        self.fill(y, y + tall, |at, out| {
            if at < y || at >= y + tall {
                return 0;
            }
            // (Within a corner's height of the top or the bottom, the sides come in along
            // the corner's curve.)
            let from_edge = (at - y).min(y + tall - at);
            let inset = if from_edge < r { r - real::sqrt((r * r - (r - from_edge) * (r - from_edge)).max(0.0)) } else { 0.0 };
            out[0] = (x + inset, x + wide - inset);
            1
        });
    }

    /// The letters words are written in now.
    fn face(&self) -> crate::font::Face {
        if self.bold { crate::font::Face::SansBold } else { crate::font::Face::Sans }
    }

    /// How wide words would be, written now.
    pub fn written_wide(&self, words: &str) -> f64 {
        let shown: alloc::string::String = words.chars().filter(|c| !c.is_control()).take(4000).collect();
        crate::font::width64(&shown, self.face(), self.letters_tall()) as f64 / 64.0 / self.k()
    }

    /// How tall the letters are in the picture's pixels.
    fn letters_tall(&self) -> u16 {
        (real::round(self.letters as f64 * self.k()) as u16).clamp(1, 3200)
    }

    pub fn triangle(&mut self, p: [(f64, f64); 3]) {
        self.corners(&p.map(|(x, y)| (near(x), near(y))));
    }

    /// A box with its sides straight up and across: filled, or only its outline.
    pub fn rect(&mut self, x: f64, y: f64, wide: f64, tall: f64, filled: bool) {
        // (Given backwards, a width or a height still makes the same box.)
        let (mut x, mut y, mut wide, mut tall) = (near(x), near(y), near(wide), near(tall));
        if wide < 0.0 {
            (x, wide) = (x + wide, -wide);
        }
        if tall < 0.0 {
            (y, tall) = (y + tall, -tall);
        }
        let side = |me: &mut Paper, x: f64, y: f64, w: f64, h: f64| me.corners(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
        if filled {
            return side(self, x, y, wide, tall);
        }
        let pen = self.pen.min(wide / 2.0 + 0.5).min(tall / 2.0 + 0.5).max(1.0);
        side(self, x, y, wide, pen);
        side(self, x, y + tall - pen, wide, pen);
        side(self, x, y + pen, pen, tall - 2.0 * pen);
        side(self, x + wide - pen, y + pen, pen, tall - 2.0 * pen);
    }

    /// One of a game's things, as its world says it's to be drawn (`game::World::draws`): a
    /// block by its corners, a ball with a mark that shows how far it has rolled; its
    /// caption, if it has one, in its middle. The ink is left as it was.
    pub fn thing(&mut self, d: &crate::game::Draw) {
        use crate::game::Outline;
        let (ink, pen) = (self.ink, self.pen);
        self.ink = d.colour & 0xFF_FFFF;
        // (A little darker than the thing: for a ball's mark; and black or white, whichever
        // shows on it, for its words.)
        let part = |shift: u32| (d.colour >> shift) & 255;
        let darker = (part(16) * 7 / 10) << 16 | (part(8) * 7 / 10) << 8 | part(0) * 7 / 10;
        let bright = part(16) * 3 + part(8) * 6 + part(0) > 1150;
        match &d.outline {
            // (A rod or a rope between two things.)
            Outline::Line(from, to) => {
                self.pen = 2.0;
                self.line(from[0], from[1], to[0], to[1]);
            }
            Outline::Corners(c) => self.corners(&c.map(|p| (near(p[0]), near(p[1])))),
            Outline::Round(at, r, turned) => {
                self.disc(at[0], at[1], *r, 0.0);
                if *r >= 5.0 {
                    let a = turned * core::f64::consts::PI / 180.0;
                    self.ink = darker;
                    self.pen = (r / 6.0).clamp(1.5, 4.0);
                    self.line(at[0] + r * 0.25 * real::cos(a), at[1] + r * 0.25 * real::sin(a), at[0] + r * 0.8 * real::cos(a), at[1] + r * 0.8 * real::sin(a));
                }
            }
        }
        if !d.caption.is_empty() {
            let tall = self.letters;
            let shown: alloc::string::String = d.caption.chars().filter(|c| !c.is_control()).take(80).collect();
            let wide = crate::font::width(&shown, crate::font::Face::Sans, tall) as f64;
            self.ink = if bright { 0x101418 } else { 0xFFFFFF };
            self.write(&shown, d.middle[0] - wide / 2.0, d.middle[1] - tall as f64 * 0.6);
        }
        self.ink = ink;
        self.pen = pen;
    }

    /// The whole paper given over to be drawn into (a world in space draws itself: `draw`
    /// is handed the dots, a row after another, and how many wide and tall), counted as
    /// drawn. A world is drawn a pixel a dot whatever the scale, and its picture enlarged
    /// smoothly: four times the pixels would be four times the work, every frame.
    pub fn whole(&mut self, draw: impl FnOnce(&mut [u32], usize, usize)) {
        let (w, h) = self.dots;
        self.drawn += w * h;
        if self.scale == 2 {
            return draw(&mut self.canvas.px, w, h);
        }
        let mut small = core::mem::take(&mut self.small);
        small.clear();
        small.resize(w * h, 0xFF_FFFF);
        draw(&mut small, w, h);
        let big = resized(&small, w, h, self.canvas.w, self.canvas.h);
        if big.len() == self.canvas.px.len() {
            self.canvas.px.copy_from_slice(&big);
        }
        self.small = small;
    }

    /// A picture put on the paper with its top left corner at (x, y), `wide` by `tall`
    /// dots (stretched or shrunk to that; laid over what's there where it's see-through).
    /// Only the part on the paper costs anything.
    pub fn picture(&mut self, img: &crate::image::Image, x: f64, y: f64, wide: f64, tall: f64) {
        self.picture_part(img, (0.0, 0.0, img.w as f64, img.h as f64), x, y, wide, tall)
    }

    /// A picture made to fill a box, its middle kept and what sticks out of the box left off
    /// (`picture_filling`).
    pub fn picture_filling(&mut self, img: &crate::image::Image, x: f64, y: f64, wide: f64, tall: f64) {
        let (wide, tall) = (near(wide), near(tall));
        if img.w == 0 || img.h == 0 || !(wide >= 0.5) || !(tall >= 0.5) {
            return;
        }
        // (As much of the picture as has the box's shape.)
        let by = (img.w as f64 / wide).min(img.h as f64 / tall);
        let (pw, ph) = (wide * by, tall * by);
        self.picture_part(img, ((img.w as f64 - pw) / 2.0, (img.h as f64 - ph) / 2.0, pw, ph), x, y, wide, tall)
    }

    /// A part of a picture (`from`: its left, top, width and height in the picture's own
    /// dots) drawn that wide and tall.
    fn picture_part(&mut self, img: &crate::image::Image, from: (f64, f64, f64, f64), x: f64, y: f64, wide: f64, tall: f64) {
        let (x, y, wide, tall) = (near(x), near(y), near(wide), near(tall));
        if img.w == 0 || img.h == 0 || !(wide >= 0.5) || !(tall >= 0.5) || !(from.2 > 0.0) || !(from.3 > 0.0) {
            return;
        }
        // (From here on in the paper's own pixels.)
        let k = self.k();
        let (x, y, wide, tall) = (x * k, y * k, wide * k, tall * k);
        let (pw, ph) = (self.canvas.w, self.canvas.h);
        let (x0, y0) = ((real::floor(x) as i64).clamp(0, pw as i64), (real::floor(y) as i64).clamp(0, ph as i64));
        let (x1, y1) = ((real::ceil(x + wide) as i64).clamp(0, pw as i64), (real::ceil(y + tall) as i64).clamp(0, ph as i64));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        // Each pixel of the paper looks at its place in the picture, between the four pixels
        // round it; a picture made much smaller is looked at over the pixels each one stands
        // for (every other one, at the most 4 by 4), so it doesn't sparkle.
        let (sx, sy) = (from.2 / wide, from.3 / tall);
        let (nx, ny) = ((sx as usize).clamp(1, 4), (sy as usize).clamp(1, 4));
        let at = |px: i64, py: i64| img.px[py.clamp(0, img.h as i64 - 1) as usize * img.w + px.clamp(0, img.w as i64 - 1) as usize];
        for py in y0..y1 {
            for px in x0..x1 {
                let (mut a, mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for j in 0..ny {
                    for i in 0..nx {
                        let u = from.0 + (px as f64 + (i as f64 + 0.5) / nx as f64 - x) * sx - 0.5;
                        let v = from.1 + (py as f64 + (j as f64 + 0.5) / ny as f64 - y) * sy - 0.5;
                        let (fu, fv) = (real::floor(u), real::floor(v));
                        let (tu, tv) = ((u - fu) as f32, (v - fv) as f32);
                        let (iu, iv) = (fu as i64, fv as i64);
                        for (c, w) in [(at(iu, iv), (1.0 - tu) * (1.0 - tv)), (at(iu + 1, iv), tu * (1.0 - tv)), (at(iu, iv + 1), (1.0 - tu) * tv), (at(iu + 1, iv + 1), tu * tv)] {
                            let ca = (c >> 24) as f32 * w;
                            a += ca;
                            r += ((c >> 16) & 255) as f32 * ca;
                            g += ((c >> 8) & 255) as f32 * ca;
                            b += (c & 255) as f32 * ca;
                        }
                    }
                }
                if a <= 0.5 {
                    continue;
                }
                let part = |v: f32| ((v / a) + 0.5).clamp(0.0, 255.0) as u32;
                let cover = (a / (nx * ny) as f32 + 0.5).clamp(0.0, 255.0) as u32;
                self.canvas.blend(px as i32, py as i32, part(r) << 16 | part(g) << 8 | part(b), cover);
            }
        }
        self.drawn += ((x1 - x0) * (y1 - y0)) as usize * 4;
    }

    /// A picture so wide and so tall with its middle at a place, turned so many degrees
    /// (clockwise): a thing's own picture in a game's world.
    pub fn picture_turned(&mut self, img: &crate::image::Image, cx: f64, cy: f64, wide: f64, tall: f64, degrees: f64) {
        let (cx, cy, wide, tall) = (near(cx), near(cy), near(wide), near(tall));
        let turned = real::fmod(near(degrees), 360.0);
        if turned.abs() < 0.05 {
            return self.picture(img, cx - wide / 2.0, cy - tall / 2.0, wide, tall);
        }
        if img.w == 0 || img.h == 0 || !(wide >= 0.5) || !(tall >= 0.5) {
            return;
        }
        let (sin, cos) = (real::sin(turned * core::f64::consts::PI / 180.0), real::cos(turned * core::f64::consts::PI / 180.0));
        // (From here on in the paper's own pixels.)
        let k = self.k();
        let (cx, cy, wide, tall) = (cx * k, cy * k, wide * k, tall * k);
        let (hw, hh) = (wide / 2.0, tall / 2.0);
        // (The box on the paper that the turned picture fits in.)
        let (ex, ey) = (hw * cos.abs() + hh * sin.abs(), hw * sin.abs() + hh * cos.abs());
        let (pw, ph) = (self.canvas.w, self.canvas.h);
        let (x0, y0) = ((real::floor(cx - ex) as i64).clamp(0, pw as i64), (real::floor(cy - ey) as i64).clamp(0, ph as i64));
        let (x1, y1) = ((real::ceil(cx + ex) as i64).clamp(0, pw as i64), (real::ceil(cy + ey) as i64).clamp(0, ph as i64));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (sx, sy) = (img.w as f64 / wide, img.h as f64 / tall);
        let at = |px: i64, py: i64| img.px[py.clamp(0, img.h as i64 - 1) as usize * img.w + px.clamp(0, img.w as i64 - 1) as usize];
        for py in y0..y1 {
            for px in x0..x1 {
                // The dot's middle, turned back into the picture's own way up.
                let (dx, dy) = (px as f64 + 0.5 - cx, py as f64 + 0.5 - cy);
                let (lx, ly) = (dx * cos + dy * sin, dy * cos - dx * sin);
                if lx.abs() > hw || ly.abs() > hh {
                    continue;
                }
                let (u, v) = ((lx + hw) * sx - 0.5, (ly + hh) * sy - 0.5);
                let (fu, fv) = (real::floor(u), real::floor(v));
                let (tu, tv) = ((u - fu) as f32, (v - fv) as f32);
                let (iu, iv) = (fu as i64, fv as i64);
                let (mut a, mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for (c, w) in [(at(iu, iv), (1.0 - tu) * (1.0 - tv)), (at(iu + 1, iv), tu * (1.0 - tv)), (at(iu, iv + 1), (1.0 - tu) * tv), (at(iu + 1, iv + 1), tu * tv)] {
                    let ca = (c >> 24) as f32 * w;
                    a += ca;
                    r += ((c >> 16) & 255) as f32 * ca;
                    g += ((c >> 8) & 255) as f32 * ca;
                    b += (c & 255) as f32 * ca;
                }
                if a <= 0.5 {
                    continue;
                }
                let part = |v: f32| ((v / a) + 0.5).clamp(0.0, 255.0) as u32;
                self.canvas.blend(px as i32, py as i32, part(r) << 16 | part(g) << 8 | part(b), (a + 0.5).clamp(0.0, 255.0) as u32);
            }
        }
        self.drawn += ((x1 - x0) * (y1 - y0)) as usize * 2;
    }

    /// Words, their top left corner at (x, y).
    pub fn write(&mut self, words: &str, x: f64, y: f64) {
        let (w, h) = self.size();
        let (x, y, tall) = (near(x), near(y), self.letters);
        // (Nothing of them would be on the paper: nothing to do.)
        if x > w as f64 || y > h as f64 || y < -(tall as f64) * 2.0 {
            return;
        }
        // (As many letters as could fit across the paper, and no more.)
        let most = (w / 2 + 64).min(4000);
        let shown: alloc::string::String = words.chars().filter(|c| !c.is_control()).take(most).collect();
        let face = self.face();
        // (Letters as tall as they are on the screen, drawn at its own pixels.)
        let (k, tall) = (self.k(), self.letters_tall());
        self.canvas.text_face(real::round(x * k * 64.0) as i32, real::round(y * k) as i32 + tall as i32 * 4 / 5, &shown, face, tall, self.ink);
        self.drawn += shown.len() * tall as usize * tall as usize / 2;
    }
}
