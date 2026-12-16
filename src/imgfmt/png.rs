//! PNG pictures, read by Theos itself (until December 2026, by the `zune-png` library).
//!
//! A PNG is a row of chunks. `IHDR` says how big the picture is and how a pixel is kept
//! (grey, colour or a number in a palette; with or without see-through; 1 to 16 bits a
//! sample); the `IDAT` chunks together are the rows, packed (`flate.rs`), each row told as
//! its difference from its neighbours in one of five ways; `PLTE` is the palette and `tRNS`
//! what's see-through where a pixel doesn't say so itself. A picture may come "interlaced":
//! seven coarser pictures one after another that fill each other in (Adam7).
//!
//! Every kind is read, into Theos's own 8 bits each of red, green, blue and how solid:
//! 16-bit samples by their upper byte, samples under 8 bits spread over the whole range.
//! What a file says about gamma or a colour profile is left unread, as it was.
//!
//! Checked pixel for pixel against the library on every kind of PNG there is, and against
//! the values the test pictures were made from (`tools/codectest png`).

use alloc::vec;
use alloc::vec::Vec;

use super::argb;
use crate::image::Image;

const DAMAGED: &str = "Damaged PNG file";

/// What `IHDR` says.
struct Head {
    w: usize,
    h: usize,
    /// Bits a sample.
    depth: usize,
    /// 0 grey, 2 colour, 3 palette, 4 grey with see-through, 6 colour with see-through.
    kind: u8,
    interlaced: bool,
}

impl Head {
    /// Samples a pixel.
    fn samples(&self) -> usize {
        match self.kind {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        }
    }
    /// Bytes in a row `wide` pixels across.
    fn row_bytes(&self, wide: usize) -> usize {
        (wide * self.samples() * self.depth).div_ceil(8)
    }
}

/// The seven passes of an interlaced picture: where each starts and how far apart its
/// pixels are, across and down.
const PASSES: [(usize, usize, usize, usize); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

pub fn decode(bytes: &[u8]) -> Result<Image, &'static str> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Not a valid PNG");
    }
    let mut head: Option<Head> = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut clear: Vec<u8> = Vec::new();
    let mut packed: Vec<u8> = Vec::new();
    let mut at = 8;
    // (A chunk: four bytes of length, four of name, the data, four of check sum.)
    while let Some(start) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes([start[0], start[1], start[2], start[3]]) as usize;
        let name = &start[4..8];
        // (A last chunk cut short: what there is of it, which for the rows may be enough.)
        let data = bytes.get(at + 8..at + 8 + len).unwrap_or(&bytes[(at + 8).min(bytes.len())..]);
        match name {
            b"IHDR" if head.is_none() => {
                if data.len() < 13 {
                    return Err("Not a valid PNG");
                }
                let be = |o: usize| u32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
                let h = Head { w: be(0), h: be(4), depth: data[8] as usize, kind: data[9], interlaced: data[12] == 1 };
                let fits = match h.kind {
                    0 => matches!(h.depth, 1 | 2 | 4 | 8 | 16),
                    3 => matches!(h.depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => matches!(h.depth, 8 | 16),
                    _ => false,
                };
                if !fits || data[10] != 0 || data[11] != 0 || data[12] > 1 {
                    return Err("Not a valid PNG");
                }
                crate::image::check_size(h.w, h.h)?;
                head = Some(h);
            }
            b"PLTE" => palette = data.chunks_exact(3).take(256).map(|c| [c[0], c[1], c[2]]).collect(),
            b"tRNS" => clear = data.to_vec(),
            b"IDAT" => packed.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let head = head.ok_or("Not a valid PNG")?;
    if head.kind == 3 && palette.is_empty() {
        return Err(DAMAGED);
    }
    // How many bytes the rows come to: each with one byte before it that says how it's told.
    let pass_size = |&(x0, y0, dx, dy): &(usize, usize, usize, usize)| ((head.w + dx - 1 - x0.min(head.w + dx - 1)) / dx, (head.h + dy - 1 - y0.min(head.h + dy - 1)) / dy);
    let whole = [(0, 0, 1, 1)];
    let passes: &[(usize, usize, usize, usize)] = if head.interlaced { &PASSES } else { &whole };
    let total: usize = passes.iter().map(|p| pass_size(p)).filter(|s| s.0 > 0).map(|(pw, ph)| (head.row_bytes(pw) + 1) * ph).sum();
    // (A little more than the rows come to is let through: some writers leave a few bytes over.)
    let (mut raw, _) = crate::flate::inflate_some(&packed, true, total + 512);
    if raw.len() < total {
        return Err(DAMAGED);
    }

    let mut px = vec![0u32; head.w * head.h];
    // Bytes back to the sample before this one in the row (for the ways a row is told).
    let step = (head.samples() * head.depth).div_ceil(8);
    let mut from = 0;
    for pass in passes {
        let (pw, ph) = pass_size(pass);
        if pw == 0 {
            continue;
        }
        let row = head.row_bytes(pw);
        for j in 0..ph {
            let start = from + j * (row + 1);
            let (before, rest) = raw.split_at_mut(start);
            let how = rest[0];
            let line = &mut rest[1..1 + row];
            // (The row above, in the same pass: nothing above the first.)
            let above: &[u8] = if j == 0 { &[] } else { &before[start - row..] };
            undo(how, line, above, step)?;
            let y = pass.1 + j * pass.3;
            place(&head, line, &palette, &clear, &mut px[y * head.w..(y + 1) * head.w], pass.0, pass.2, pw);
        }
        from += (row + 1) * ph;
    }
    let opaque = px.iter().all(|&p| p >> 24 == 255);
    Ok(Image { w: head.w, h: head.h, px, opaque })
}

/// A row as it is, from how it was told: as it is (0), or each byte as its difference from
/// the one a pixel before (1), from the one above (2), from the mean of those two (3), or
/// from whichever of before, above and above-before is nearest to before + above -
/// above-before (4, Paeth's way).
fn undo(how: u8, line: &mut [u8], above: &[u8], step: usize) -> Result<(), &'static str> {
    // (With no row above, "above" is nothing: the first row of the picture or of a pass.)
    let step = step.min(line.len());
    match (how, above.len() == line.len()) {
        (0, _) | (2, false) => {}
        // (Paeth's way with nothing above comes to "the one before".)
        (1, _) | (4, false) => {
            for i in step..line.len() {
                line[i] = line[i].wrapping_add(line[i - step]);
            }
        }
        (2, true) => {
            for (b, a) in line.iter_mut().zip(above) {
                *b = b.wrapping_add(*a);
            }
        }
        (3, false) => {
            for i in step..line.len() {
                line[i] = line[i].wrapping_add(line[i - step] / 2);
            }
        }
        (3, true) => {
            for i in 0..step {
                line[i] = line[i].wrapping_add(above[i] / 2);
            }
            for i in step..line.len() {
                line[i] = line[i].wrapping_add(((line[i - step] as u16 + above[i] as u16) / 2) as u8);
            }
        }
        (4, true) => {
            for i in 0..step {
                line[i] = line[i].wrapping_add(above[i]);
            }
            for i in step..line.len() {
                let (a, b, c) = (line[i - step] as i32, above[i] as i32, above[i - step] as i32);
                let guess = a + b - c;
                let (da, db, dc) = ((guess - a).abs(), (guess - b).abs(), (guess - c).abs());
                let nearest = if da <= db && da <= dc {
                    a
                } else if db <= dc {
                    b
                } else {
                    c
                };
                line[i] = line[i].wrapping_add(nearest as u8);
            }
        }
        _ => return Err(DAMAGED),
    }
    Ok(())
}

/// A row's samples as pixels, put `apart` apart from `first` on in the picture's row.
#[allow(clippy::too_many_arguments)]
fn place(head: &Head, line: &[u8], palette: &[[u8; 3]], clear: &[u8], out: &mut [u32], first: usize, apart: usize, count: usize) {
    // (A sample of 16 bits: its upper byte and the two together, the second for telling
    // the one colour that's see-through.)
    let wide = |i: usize| (line[i] as u16) << 8 | line[i + 1] as u16;
    // The one grey or colour that's see-through, where the pixels don't say themselves.
    let key = |k: usize| clear.get(k * 2..k * 2 + 2).map(|c| (c[0] as u16) << 8 | c[1] as u16);
    let grey_key = if head.kind == 0 { key(0) } else { None };
    let colour_key = if head.kind == 2 { key(0).zip(key(1)).zip(key(2)).map(|((r, g), b)| [r, g, b]) } else { None };
    // The two commonest kinds, a whole row at a time.
    if apart == 1 && head.depth == 8 && (head.kind == 6 || (head.kind == 2 && colour_key.is_none())) {
        if head.kind == 6 {
            for (o, c) in out[first..first + count].iter_mut().zip(line.chunks_exact(4)) {
                *o = argb(c[3], c[0], c[1], c[2]);
            }
        } else {
            for (o, c) in out[first..first + count].iter_mut().zip(line.chunks_exact(3)) {
                *o = argb(255, c[0], c[1], c[2]);
            }
        }
        return;
    }
    for i in 0..count {
        let p = match (head.kind, head.depth) {
            (0, 8) => {
                let v = line[i];
                argb(if grey_key == Some(v as u16) { 0 } else { 255 }, v, v, v)
            }
            (0, 16) => {
                let v = line[i * 2];
                argb(if grey_key == Some(wide(i * 2)) { 0 } else { 255 }, v, v, v)
            }
            (0, depth) | (3, depth) => {
                // (Several samples to a byte, the first in its upper bits.)
                let bit = i * depth;
                let v = if depth == 8 { line[i] } else { (line[bit / 8] >> (8 - depth - bit % 8)) & ((1 << depth) - 1) };
                if head.kind == 3 {
                    let [r, g, b] = palette.get(v as usize).copied().unwrap_or([0, 0, 0]);
                    argb(clear.get(v as usize).copied().unwrap_or(255), r, g, b)
                } else {
                    // (Spread over the whole range: 1 bit is 0 or 255, 2 bits 0, 85, 170, 255.)
                    let g = (v as u32 * 255 / ((1 << depth) - 1)) as u8;
                    argb(if grey_key == Some(v as u16) { 0 } else { 255 }, g, g, g)
                }
            }
            (4, 8) => argb(line[i * 2 + 1], line[i * 2], line[i * 2], line[i * 2]),
            (4, _) => argb(line[i * 4 + 2], line[i * 4], line[i * 4], line[i * 4]),
            (2, 8) => {
                let c = &line[i * 3..i * 3 + 3];
                argb(if colour_key == Some([c[0] as u16, c[1] as u16, c[2] as u16]) { 0 } else { 255 }, c[0], c[1], c[2])
            }
            (2, _) => {
                let o = i * 6;
                argb(if colour_key == Some([wide(o), wide(o + 2), wide(o + 4)]) { 0 } else { 255 }, line[o], line[o + 2], line[o + 4])
            }
            (_, 8) => argb(line[i * 4 + 3], line[i * 4], line[i * 4 + 1], line[i * 4 + 2]),
            _ => argb(line[i * 8 + 6], line[i * 8], line[i * 8 + 2], line[i * 8 + 4]),
        };
        out[first + i * apart] = p;
    }
}
