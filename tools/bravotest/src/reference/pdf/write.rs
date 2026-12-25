//! (Only what saving a changed PDF took of `src/pdf/write.rs` on 24 December 2026.)
//! Writing PDF files: a low-level object writer (also used to save edited PDFs), and
//! `DocPdf`, which makes new PDFs from text, rectangles and photos (Writer's "Save as PDF",
//! PDFs from photos). Text uses the Noto fonts, embedded with only the glyphs used.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub fn zlib(data: &[u8]) -> Vec<u8> {
    crate::flate::deflate_zlib(data)
}

/// A number as PDF writes it (up to 3 decimals, no exponent).
pub fn num(v: f32) -> String {
    let neg = v < 0.0;
    let m = (if neg { -v } else { v } * 1000.0 + 0.5) as i64;
    let (int, frac) = (m / 1000, m % 1000);
    let mut s = if neg && m != 0 { String::from("-") } else { String::new() };
    s += &format!("{}", int);
    if frac != 0 {
        let f = format!("{:03}", frac);
        s.push('.');
        s.push_str(f.trim_end_matches('0'));
    }
    s
}

/// Numbered objects, written out with a cross-reference table.
pub struct PdfOut {
    objs: Vec<Option<Vec<u8>>>,
}

impl PdfOut {
    pub fn new() -> PdfOut {
        PdfOut { objs: Vec::new() }
    }
    /// Reserve an object number.
    pub fn alloc(&mut self) -> u32 {
        self.objs.push(None);
        self.objs.len() as u32
    }
    pub fn set(&mut self, id: u32, body: Vec<u8>) {
        self.objs[id as usize - 1] = Some(body);
    }
    pub fn add(&mut self, body: Vec<u8>) -> u32 {
        let id = self.alloc();
        self.set(id, body);
        id
    }
    pub fn add_str(&mut self, body: &str) -> u32 {
        self.add(Vec::from(body.as_bytes()))
    }
    /// A stream object: `dict` is the inside of the dictionary (without << >> and Length).
    pub fn stream_body(dict: &str, data: &[u8], compress: bool) -> Vec<u8> {
        let (data, filter) = if compress { (zlib(data), " /Filter /FlateDecode") } else { (Vec::from(data), "") };
        let mut b = Vec::from(format!("<< {}{} /Length {} >>\nstream\n", dict, filter, data.len()).as_bytes());
        b.extend_from_slice(&data);
        b.extend_from_slice(b"\nendstream");
        b
    }
    pub fn add_stream(&mut self, dict: &str, data: &[u8], compress: bool) -> u32 {
        self.add(Self::stream_body(dict, data, compress))
    }

    pub fn finish(self, root: u32, info: Option<u32>) -> Vec<u8> {
        let mut out = Vec::from(&b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n"[..]);
        let mut offsets = Vec::with_capacity(self.objs.len());
        for (i, o) in self.objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            match o {
                Some(b) => out.extend_from_slice(b),
                None => out.extend_from_slice(b"null"),
            }
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", self.objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
        }
        let info = info.map(|i| format!(" /Info {} 0 R", i)).unwrap_or_default();
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root {} 0 R{} >>\nstartxref\n{}\n%%EOF\n", self.objs.len() + 1, root, info, xref).as_bytes());
        out
    }
}

