//! Saving an edited PDF: the pages chosen (from one or more PDFs, in any order, turned),
//! photos as new pages, and what was added on top (text, drawing, highlights, signatures).
//! What's written is worked out by the program in Bravo `save.bravo`; here, what's to be saved
//! handed to it, and what it gives (rows of bytes, and stretches of the files the pages come
//! from) put together.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::file::PdfFile;
use super::write::zlib;
use crate::pdfpart::{ask, record_of, Counted, Items, Value};

/// Something added on top of a page, in the page's own (PDF user space) points.
#[derive(Clone, Debug)]
pub enum Overlay {
    Text { x: f32, y: f32, size: f32, color: u32, text: String },
    Ink { strokes: Vec<Vec<(f32, f32)>>, width: f32, color: u32 },
    Highlight { x0: f32, y0: f32, x1: f32, y1: f32, color: u32 },
}

/// A photo page: a JPEG, or raw RGB pixels.
#[derive(Clone)]
pub enum Photo {
    Jpeg { data: Vec<u8>, w: usize, h: usize, gray: bool },
    Rgb { px: Vec<u8>, w: usize, h: usize },
}

impl Photo {
    pub fn size(&self) -> (usize, usize) {
        match self {
            Photo::Jpeg { w, h, .. } | Photo::Rgb { w, h, .. } => (*w, *h),
        }
    }
    /// The page a photo goes on: Letter, turned to suit the photo, in points.
    pub fn page_size(&self) -> (f32, f32) {
        let (w, h) = self.size();
        if w > h {
            (792.0, 612.0)
        } else {
            (612.0, 792.0)
        }
    }
    /// Where the photo sits on its page (x, y from the bottom-left, w, h).
    pub fn placement(&self) -> (f32, f32, f32, f32) {
        let (pw, ph) = self.page_size();
        let (w, h) = self.size();
        let (aw, ah) = (pw - 72.0, ph - 72.0);
        let s = (aw / w.max(1) as f32).min(ah / h.max(1) as f32);
        let (dw, dh) = (w as f32 * s, h as f32 * s);
        ((pw - dw) / 2.0, (ph - dh) / 2.0, dw, dh)
    }
}

pub enum PageSrc<'a> {
    Pdf { file: &'a PdfFile, index: usize },
    Photo(&'a Photo),
    /// A blank sheet of Letter paper, upright or on its side.
    Blank { on_its_side: bool },
}

pub struct OutPage<'a> {
    pub src: PageSrc<'a>,
    /// Extra turn (degrees, multiple of 90).
    pub rotate: i32,
    pub overlays: &'a [Overlay],
}

fn text(t: &str) -> Value {
    Value::Text(Counted::new(String::from(t)))
}

fn numbers(l: impl IntoIterator<Item = f32>) -> Value {
    Value::of_items(l.into_iter().map(|x| Value::Number(x as f64)).collect())
}

/// One of the program's records.
fn record(name: &str, fields: Vec<Value>) -> Option<Value> {
    Some(Value::Record(record_of(name)?, Counted::new(Items(fields))))
}

/// What was added to a page, as the program takes it (`Added`).
fn added(all: &[Overlay]) -> Option<Value> {
    let one = |o: &Overlay| {
        let (kind, color, size, places, strokes, words) = match o {
            Overlay::Text { x, y, size, color, text: t } => (1, *color, *size, vec![*x, *y], Vec::new(), t.as_str()),
            Overlay::Ink { strokes, width, color } => (2, *color, *width, strokes.iter().flatten().flat_map(|&(x, y)| [x, y]).collect(), strokes.iter().map(|s| Value::Whole(s.len() as i64)).collect(), ""),
            Overlay::Highlight { x0, y0, x1, y1, color } => (3, *color, 0.0, vec![*x0, *y0, *x1, *y1], Vec::new(), ""),
        };
        record("Added", vec![Value::Whole(kind), Value::Whole(color as i64), Value::Number(size as f64), numbers(places), Value::of_items(strokes), text(words)])
    };
    Some(Value::of_items(all.iter().map(one).collect::<Option<Vec<_>>>()?))
}

/// The content stream for overlays.
pub fn overlay_content(ov: &[Overlay]) -> String {
    added(ov).and_then(|a| ask("over_the_page", vec![a])).map_or(String::new(), Value::into_text)
}

/// Write the new PDF.
pub fn save(pages: &[OutPage], title: Option<&str>) -> Vec<u8> {
    // The files the pages come from, each once.
    let mut files: Vec<&PdfFile> = Vec::new();
    let mut photos = Vec::new();
    let mut sheets = Vec::new();
    for p in pages {
        let (file, which) = match p.src {
            PageSrc::Pdf { file, index } => {
                let k = files.iter().position(|f| core::ptr::eq(*f, file)).unwrap_or_else(|| {
                    files.push(file);
                    files.len() - 1
                });
                (k as i64 + 1, index as i64 + 1)
            }
            // (A blank sheet: no file and no photo, only which way it lies.)
            PageSrc::Blank { on_its_side } => (-1, on_its_side as i64),
            PageSrc::Photo(ph) => {
                let (pw, phh) = ph.page_size();
                let (x, y, w, h) = ph.placement();
                let (jpeg, bytes, gray) = match ph {
                    Photo::Jpeg { data, gray, .. } => (true, data.clone(), *gray),
                    Photo::Rgb { px, .. } => (false, zlib(px), false),
                };
                let (wide, tall) = ph.size();
                photos.push(record("Photo", vec![Value::Truth(jpeg), Value::of_bytes(bytes), Value::Whole(wide as i64), Value::Whole(tall as i64), Value::Truth(gray), numbers([pw, phh, x, y, w, h])]));
                (0, photos.len() as i64)
            }
        };
        sheets.push(added(p.overlays).and_then(|a| record("Sheet", vec![Value::Whole(file), Value::Whole(which), Value::Whole(p.rotate as i64), a])));
    }
    let all = |l: Vec<Option<Value>>| l.into_iter().collect::<Option<Vec<_>>>().map_or(Value::Nothing, Value::of_items);
    let held: Vec<Value> = files.iter().map(|f| f.held()).collect();
    let args = vec![Value::of_items(held.clone()), all(sheets), all(photos), text(title.unwrap_or("")), Value::Truth(title.is_some())];
    let Some(pieces) = ask("saved", args) else { return Vec::new() };
    let mut out = Vec::new();
    for p in pieces.items() {
        let at = |k: usize| p.field(k).map_or(0, Value::whole) as usize;
        match held.get(at(1).wrapping_sub(1)) {
            Some(f) => out.extend_from_slice(super::file::bytes_of(f).get(at(2)..at(2).saturating_add(at(3))).unwrap_or(&[])),
            None => out.extend_from_slice(p.field(0).map_or(&[], Value::bytes)),
        }
    }
    out
}
