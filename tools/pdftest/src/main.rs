//! Host test for Theos's PDF reader: renders every page of the given PDFs to PNG files.
//! Usage: pdftest <out-folder> <scale (pixels per point)> <file.pdf>...
//!        pdftest edit <out-folder> <file.pdf> <photo.jpg>   (pages, a photo and things added, saved)
//!        pdftest check   (lines' three kinds of join, and a font's letters that share pieces,
//!        drawn and looked at)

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
/// The films' and songs' program in Bravo (`src/media/media.bravo`), which the film readers
/// built in here ask, read from its source as the kernel's parts are.
#[allow(dead_code)]
#[path = "../../bravotest/src/mediapart_host.rs"]
mod mediapart;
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
/// What the PDF reader asks its program in Bravo through (from its source, with machine code).
mod pdfpart {
    pub use crate::host_parts::{Counted, Items, Value};
    pub fn ask(function: &str, args: Vec<Value>) -> Option<Value> {
        change(function, args).0
    }
    pub fn change(function: &str, args: Vec<Value>) -> (Option<Value>, Option<Value>) {
        crate::host_parts::change_here("pdf", function, args)
    }
    pub fn record_of(name: &str) -> Option<u32> {
        crate::host_parts::record_of("pdf", name)
    }
    pub fn choice_of(name: &str) -> Option<u16> {
        crate::host_parts::choice_of("pdf", name)
    }
}
#[path = "../../bravotest/src/runnable.rs"]
mod runnable;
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

/// A PDF of the things given, numbered from 1 (the first its catalog).
fn made(things: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut at = Vec::new();
    for (i, t) in things.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(t);
        out.extend(b"\nendobj\n");
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", things.len() + 1).bytes());
    for a in at {
        out.extend(format!("{:010} 00000 n \n", a).bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", things.len() + 1, table).bytes());
    out
}

/// One page of 200 by 200 points, with this drawing and these resources, and more things from
/// number 5 on.
fn page(drawing: &str, resources: &str, more: &[Vec<u8>]) -> gfx::Canvas {
    let mut things: Vec<Vec<u8>> = [
        String::from("<< /Type /Catalog /Pages 2 0 R >>"),
        String::from("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << {} >> >>", resources),
        format!("<< /Length {} >>\nstream\n{}\nendstream", drawing.len(), drawing),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect();
    things.extend_from_slice(more);
    let file = pdf::file::PdfFile::open(made(&things)).expect("the test's own PDF");
    pdf::render::PdfDoc::new(file).render(0, 1.0, 0)
}

fn check(what: &str, fine: bool, seen: String) -> bool {
    println!("{}  {}{}", if fine { "ok  " } else { "FAIL" }, what, if fine { String::new() } else { format!(": {}", seen) });
    fine
}

/// Lines' joins, on a thick blue Λ: a mitre reaches past its apex (to 192 points up), a round
/// join to 180, a bevel to 174.
fn joins() -> bool {
    let tips: Vec<(bool, bool)> = (0..3)
        .map(|j| {
            let c = page(&format!("q 20 w 0 0 1 RG {} j 30 30 m 100 170 l 170 30 l S Q", j), "", &[]);
            let blue = |x: usize, y: usize| {
                let p = c.px[y * c.w + x];
                (p & 255) > 200 && ((p >> 16) & 255) < 80
            };
            (blue(100, 12), blue(100, 22))
        })
        .collect();
    check("lines joined with a point, round and cut off", tips == [(true, true), (false, true), (false, false)], format!("12 and 22 below the top: {:?}", tips))
}

/// A PostScript (Type 1) font of two letters, as LaTeX's are: A, a box, drawn wholly by a piece
/// letters share; B, the same with a slight rise along its top (a "flex": the font's first three
/// shared pieces).
fn shared_pieces() -> bool {
    let close = |b: &[u8], key: u16| -> Vec<u8> {
        let mut r = key;
        [0u8; 4]
            .iter()
            .chain(b)
            .map(|&p| {
                let c = p ^ (r >> 8) as u8;
                r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
                c
            })
            .collect()
    };
    // A letter's program: numbers, and commands by their letters.
    let program = |words: &str| -> Vec<u8> {
        let mut out = Vec::new();
        for w in words.split_whitespace() {
            match w.parse::<i32>() {
                Ok(n @ -107..=107) => out.push((n + 139) as u8),
                Ok(n) if n > 0 => out.extend([(247 + ((n - 108) >> 8)) as u8, (n - 108) as u8]),
                Ok(n) => out.extend([(251 + ((-n - 108) >> 8)) as u8, (-n - 108) as u8]),
                Err(_) => out.extend(match w {
                    "hsbw" => &[13][..],
                    "rmoveto" => &[21],
                    "vmoveto" => &[4],
                    "hlineto" => &[6],
                    "vlineto" => &[7],
                    "closepath" => &[9],
                    "callsubr" => &[10],
                    "return" => &[11],
                    "endchar" => &[14],
                    "callothersubr" => &[12, 16],
                    "pop" => &[12, 17],
                    "setcurrentpoint" => &[12, 33],
                    _ => panic!("{}", w),
                }),
            }
        }
        close(&out, 4330)
    };
    let pieces = ["3 0 callothersubr pop pop setcurrentpoint return", "0 1 callothersubr return", "0 2 callothersubr return", "return", "600 hlineto 700 vlineto -600 hlineto closepath return"];
    let rise = "1 callsubr -300 0 rmoveto 2 callsubr 200 0 rmoveto 2 callsubr -100 40 rmoveto 2 callsubr -100 0 rmoveto 2 callsubr -100 0 rmoveto 2 callsubr -100 -40 rmoveto 2 callsubr -100 0 rmoveto 2 callsubr 50 100 700 0 callsubr";
    let letters = [(".notdef", String::from("0 1000 hsbw endchar")), ("A", String::from("100 1000 hsbw 0 vmoveto 4 callsubr endchar")), ("B", format!("100 1000 hsbw 0 vmoveto 600 hlineto 700 vlineto {} closepath endchar", rise))];
    let mut inside = format!("dup /Private 8 dict dup begin\n/RD{{string currentfile exch readstring pop}}executeonly def\n/lenIV 4 def\n/Subrs {} array\n", pieces.len()).into_bytes();
    for (k, p) in pieces.iter().enumerate() {
        let p = program(p);
        inside.extend(format!("dup {} {} RD ", k, p.len()).bytes());
        inside.extend(p);
        inside.extend(b" NP\n");
    }
    inside.extend(format!("ND\n2 index /CharStrings {} dict dup begin\n", letters.len()).bytes());
    for (name, p) in &letters {
        let p = program(p);
        inside.extend(format!("/{} {} RD ", name, p.len()).bytes());
        inside.extend(p);
        inside.extend(b" ND\n");
    }
    inside.extend(b"end\nend\nreadonly put\nmark currentfile closefile\n");
    let mut font = b"%!PS-AdobeFont-1.0: Made\n/FontName /Made def\n/Encoding StandardEncoding def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\ncurrentfile eexec\n".to_vec();
    let clear = font.len();
    font.extend(close(&inside, 55665));
    let mut file = format!("<< /Length {} /Length1 {} /Length2 {} /Length3 0 >>\nstream\n", font.len(), clear, font.len() - clear).into_bytes();
    file.extend(&font);
    file.extend(b"\nendstream");
    let more = [
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Made /FirstChar 65 /LastChar 66 /Widths [1000 1000] /FontDescriptor 6 0 R >>".to_vec(),
        b"<< /Type /FontDescriptor /FontName /Made /Flags 4 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 800 /Descent 0 /CapHeight 700 /StemV 80 /FontFile 7 0 R >>".to_vec(),
        file,
    ];
    let c = page("BT /F1 90 Tf 10 50 Td (AB) Tj ET", "/Font << /F1 5 0 R >>", &more);
    let dark = |x: f32, y: f32| c.px[(199.0 - y) as usize * c.w + x as usize] & 0xFF < 90;
    // (The middle of A; B's middle, the rise above its flat top, and beside the rise.)
    let seen = [dark(46.0, 80.0), dark(136.0, 80.0), dark(136.0, 114.5), dark(111.0, 114.5)];
    check("a font's letters made of pieces they share, and a slight curve", seen == [true, true, true, false], format!("{:?}", seen))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| runnable::runnable(b));
    });
    if args.get(1).map(String::as_str) == Some("check") {
        let fine = [joins(), shared_pieces()];
        std::process::exit(fine.contains(&false) as i32);
    }
    if args.len() < 4 {
        eprintln!("usage: pdftest <out-folder> <scale> <file.pdf>...");
        std::process::exit(2);
    }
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
