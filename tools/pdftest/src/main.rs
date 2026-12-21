//! Host test for Theos's PDF reader: renders every page of the given PDFs to PNG files.
//! Usage: pdftest <out-folder> <scale (pixels per point)> <file.pdf>...

extern crate alloc;

macro_rules! kprintln {
    ($($t:tt)*) => { println!($($t)*) };
}

/// (Theos's own locks, which the shared files reach as `crate::sync`.)
#[path = "../../../src/sync.rs"]
#[allow(dead_code)]
mod sync;
#[path = "../../../src/math/mod.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../../src/raster.rs"]
#[allow(dead_code)]
mod raster;
#[path = "../../../src/fontfile/mod.rs"]
#[allow(dead_code)]
mod fontfile;
#[path = "../../../src/font.rs"]
#[allow(dead_code)]
mod font;
#[path = "../../../src/gfx.rs"]
#[allow(dead_code)]
mod gfx;
#[path = "../../../src/flate.rs"]
#[allow(dead_code)]
mod flate;
// The picture readers (`src/image.rs`) bring every photo format, and HEIF and WebP bring the
// video decoders with them: the same pieces mediatest has.
/// The kernel's parts in Bravo, run here as the kernel runs them (`crate::parts::ask`): songs'
/// tags and photos' EXIF are read by `src/parts/tags.bravo`.
#[allow(dead_code)]
#[path = "../../bravotest/src/host_parts.rs"]
mod host_parts;
mod parts {
    pub use crate::host_parts::{ask, Val};
}
#[path = "../../../src/imgfmt/mod.rs"]
#[allow(dead_code)]
mod imgfmt;
#[path = "../../../src/media/mod.rs"]
#[allow(dead_code)]
mod media;
#[path = "../../../src/video/bits.rs"]
#[allow(dead_code)]
pub mod bits;
#[path = "../../../src/video/tables.rs"]
#[allow(dead_code)]
pub mod tables;
#[path = "../../../src/video/h264d.rs"]
#[allow(dead_code)]
pub mod h264d;
#[path = "../../../src/video/h264cavlc.rs"]
#[allow(dead_code)]
pub mod h264cavlc;
#[path = "../../../src/video/h264cabac.rs"]
#[allow(dead_code)]
pub mod h264cabac;
#[path = "../../../src/video/h264.rs"]
#[allow(dead_code)]
pub mod h264;
#[path = "../../../src/video/aac.rs"]
#[allow(dead_code)]
pub mod aac;
#[path = "../../../src/video/mp4src.rs"]
#[allow(dead_code)]
pub mod mp4src;
#[path = "../../../src/video/mp4read.rs"]
#[allow(dead_code)]
pub mod mp4read;
#[path = "../../../src/video/avi.rs"]
#[allow(dead_code)]
pub mod avi;
/// The kernel's module layout, for `crate::video::...` paths.
mod video {
    pub use super::{aac, avi, bits, h264d, mp4read, mp4src, tables};
}
/// What the decoders ask of the kernel: no other cores here.
#[allow(dead_code)]
mod smp {
    pub fn can_spawn() -> bool {
        false
    }
    pub fn spawn(t: Box<dyn FnOnce() + Send>) -> Result<(), Box<dyn FnOnce() + Send>> {
        Err(t)
    }
    pub fn sleep_on(_w: &core::sync::atomic::AtomicU64, _seen: u64) {}
    pub fn ring() {}
    pub fn threads() -> usize {
        1
    }
    pub fn run(n: usize, f: &(dyn Fn(usize) + Sync)) {
        (0..n).for_each(f)
    }
}
#[allow(dead_code)]
mod cpu {
    pub fn now_us() -> u64 {
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
    }
}
#[path = "../../../src/image.rs"]
#[allow(dead_code)]
mod image;
#[path = "../../../src/pdf/mod.rs"]
#[allow(dead_code)]
mod pdf;

use std::fs;
use std::path::Path;
use std::time::Instant;

fn png(path: &Path, w: usize, h: usize, px: &[u32]) {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let p = px[y * w + x];
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let z = crate::flate::deflate_zlib(&raw);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let chunk = |out: &mut Vec<u8>, t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend_from_slice(d);
        out.extend_from_slice(&c);
        let mut crc = 0xFFFF_FFFFu32;
        for &b in &c {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
            }
        }
        out.extend_from_slice(&(!crc).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    fs::write(path, out).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: pdftest <out-folder> <scale> <file.pdf>...");
        std::process::exit(2);
    }
    println!("crypto self-test: {}", pdf::crypt::selftest());
    if args[1] == "edit" {
        edit_test(Path::new(&args[2]), &args[3], &args[4]);
        return;
    }
    let out = Path::new(&args[1]);
    fs::create_dir_all(out).unwrap();
    let scale: f32 = args[2].parse().unwrap_or(1.0);
    for f in &args[3..] {
        let data = fs::read(f).expect("read");
        let stem = Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        let t = Instant::now();
        match pdf::file::PdfFile::open(data) {
            Ok(file) => {
                let n = file.pages.len();
                println!("{}: {} pages, opened in {:?}", f, n, t.elapsed());
                let doc = pdf::render::PdfDoc::new(file);
                for i in 0..n.min(8) {
                    let t = Instant::now();
                    let c = doc.render(i, scale, 0);
                    println!("  page {} {}x{} in {:?}", i + 1, c.w, c.h, t.elapsed());
                    png(&out.join(format!("{}-{}.png", stem, i)), c.w, c.h, &c.px);
                }
            }
            Err(e) => println!("{}: couldn't open: {}", f, e),
        }
    }
}

#[allow(dead_code)]
fn edit_test(out: &Path, input: &str, photo: &str) {
    use pdf::edit::{OutPage, Overlay, PageSrc, Photo};
    let file = pdf::file::PdfFile::open(fs::read(input).unwrap()).unwrap();
    let jpg = fs::read(photo).unwrap();
    let im = image::decode(&jpg).unwrap();
    let ph = Photo::Jpeg { data: jpg.clone(), w: im.w, h: im.h, gray: false };
    let ov = vec![
        Overlay::Highlight { x0: 50.0, y0: 680.0, x1: 400.0, y1: 720.0, color: 0xFFDC00 },
        Overlay::Text { x: 60.0, y: 400.0, size: 18.0, color: 0xC81E1E, text: String::from("Added by Theos - café\nsecond line") },
        Overlay::Ink { strokes: vec![vec![(60.0, 300.0), (120.0, 340.0), (180.0, 290.0), (240.0, 350.0)]], width: 3.0, color: 0x1E3CAA },
    ];
    let none: Vec<Overlay> = Vec::new();
    let mut pages = vec![OutPage { src: PageSrc::Pdf { file: &file, index: 0 }, rotate: 0, overlays: &ov }];
    pages.push(OutPage { src: PageSrc::Photo(&ph), rotate: 0, overlays: &none });
    pages.push(OutPage { src: PageSrc::Pdf { file: &file, index: 0 }, rotate: 90, overlays: &none });
    let bytes = pdf::edit::save(&pages, Some("Edited by Theos"));
    let p = out.join("edited.pdf");
    fs::write(&p, &bytes).unwrap();
    println!("edited.pdf: {} bytes", bytes.len());
    let f2 = pdf::file::PdfFile::open(bytes).unwrap();
    let doc = pdf::render::PdfDoc::new(f2);
    for i in 0..doc.file.pages.len() {
        let c = doc.render(i, 0.8, 0);
        png(&out.join(format!("edited-{}.png", i)), c.w, c.h, &c.px);
    }
}
