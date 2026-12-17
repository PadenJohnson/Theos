//! codectest: Theos's own packing and picture codecs, tried on the computer they're written
//! on, against the libraries they took the place of and against other programs.
//!
//! Usage: cargo run --release --target <this computer> -- [flate] [files or folders...]
//!   flate   packing and unpacking (`src/flate.rs`) against the `miniz_oxide` library:
//!           every kind of stream unpacked to the same bytes; what Theos packs unpacked
//!           again by both; how small and how quick beside the library; damaged streams
//!   png     the PNG reader (`src/imgfmt/png.rs`) against the `zune-png` library, pixel for
//!           pixel, on the .png files in the folders given; where a NAME.argb is beside a
//!           NAME.png (`make_pngs.py` makes every kind of PNG with one), against that too
//!   jpeg    the JPEG reader (`src/imgfmt/jpeg.rs`) on the .jpg files in the folders given:
//!           against the pixels in NAME.rgb where there's one beside it (`make_jpegs.py`
//!           makes many kinds, each with what libjpeg, the standard decoder, gives), and
//!           beside the `zune-jpeg` library: how far each is from the other, how quick;
//!           read at 1, 2 and 4 eighths of the size, against libjpeg's own readings at
//!           those sizes where `make_jpeg_small.py` has kept them (NAME.e1.rgb ...)
//!   jpegout the JPEG writer (`src/imgfmt/jpegout.rs`) on the folders given: for every
//!           NAME.rgb with NAME.qNN.jpg files beside it (`make_jpegout.py` makes them: the
//!           pixels, and what libjpeg, the standard encoder, writes for them at quality
//!           NN), Theos's file has to be the same byte for byte; read back by Theos and by
//!           the library; how small, how true and how quick beside the `jpeg-encoder` library
//!   jpegspeed, jpegoutspeed FOLDER   the reader, or the writer, alone on the photos given,
//!           for timing or a profiler
//!   jpegsmall FILE EIGHTHS OUT   one picture read at so many eighths, written as .rgb

extern crate alloc;

#[path = "../../../src/flate.rs"]
#[allow(dead_code)]
mod flate;

/// (What Theos's picture readers give, and its limit on a picture's size: `src/image.rs`.)
mod image {
    #[derive(Clone)]
    pub struct Image {
        pub w: usize,
        pub h: usize,
        pub px: Vec<u32>,
        pub opaque: bool,
    }
    pub fn check_size(w: usize, h: usize) -> Result<(), &'static str> {
        if w == 0 || h == 0 || w > 12_000 || h > 12_000 || w * h > 100_000_000 {
            Err("Image too large")
        } else {
            Ok(())
        }
    }
}

/// (Theos's picture readers find this beside them, in `src/imgfmt/mod.rs`.)
#[inline]
pub fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

#[path = "../../../src/imgfmt/png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../../../src/imgfmt/jpeg.rs"]
#[allow(dead_code)]
mod jpeg;
#[path = "../../../src/imgfmt/jpegout.rs"]
mod jpegout;
#[path = "../../../src/math/par.rs"]
#[allow(dead_code)]
pub mod par;
/// (Where Theos's sources look for the work-sharing: `crate::math::par`.)
mod math {
    pub use crate::par;
}

/// Work shared over this computer's cores, as Theos shares it over its own.
fn on_every_core(n: usize, f: &(dyn Fn(usize) + Sync)) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |p| p.get()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= n {
                    break;
                }
                f(i);
            });
        }
    });
}

use std::time::Instant;

struct Tally {
    checks: u32,
    failed: u32,
}

impl Tally {
    fn ok(&mut self, what: &str, good: bool) {
        self.checks += 1;
        self.failed += !good as u32;
        println!("{}  {}", if good { "ok  " } else { "FAIL" }, what);
    }
}

/// A row of numbers that looks random and is the same every run.
struct Rand(u64);
impl Rand {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// Bytes of many kinds to pack: nothing, one byte, runs, noise, words, numbers, and
/// mixtures, small and big.
fn made_up() -> Vec<(String, Vec<u8>)> {
    let mut r = Rand(0x2545_F491_4F6C_DD1D);
    let mut v: Vec<(String, Vec<u8>)> = Vec::new();
    v.push(("nothing".into(), Vec::new()));
    v.push(("one byte".into(), vec![7]));
    v.push(("two bytes".into(), vec![7, 7]));
    v.push(("three the same".into(), vec![9; 3]));
    v.push(("a million zeros".into(), vec![0; 1_000_000]));
    v.push(("a run of 258 and one more".into(), vec![b'a'; 259]));
    v.push(("every byte once".into(), (0..=255u8).collect()));
    v.push(("noise, 300,000 bytes".into(), (0..300_000).map(|_| r.next() as u8).collect()));
    v.push(("noise of four values".into(), (0..200_000).map(|_| b"ACGT"[r.below(4) as usize]).collect()));
    let words = ["the ", "garden ", "club ", "newsletter ", "spring ", "tomatoes ", "and ", "peppers ", "of ", "a ", "\n", "twelve ", "members "];
    let mut text = Vec::new();
    while text.len() < 500_000 {
        text.extend_from_slice(words[r.below(words.len() as u64) as usize].as_bytes());
    }
    v.push(("words, 500,000 bytes".into(), text.clone()));
    v.push(("numbers counting up (16-bit)".into(), (0..60_000u16).flat_map(|k| k.to_le_bytes()).collect()));
    // A repeat exactly as far back as the window reaches, and one just past it.
    let mut far = (0..40_000).map(|_| r.next() as u8).collect::<Vec<u8>>();
    let again = far[..300].to_vec();
    far.truncate(32768);
    far.extend_from_slice(&again);
    v.push(("a repeat 32,768 bytes back".into(), far.clone()));
    far.insert(300, 1);
    v.push(("a repeat 32,769 bytes back".into(), far));
    // Stretches of each kind after one another (so blocks of different kinds follow).
    let mut mixed = Vec::new();
    for k in 0..40 {
        match k % 4 {
            0 => mixed.extend((0..20_000).map(|_| r.next() as u8)),
            1 => mixed.extend(std::iter::repeat(k as u8).take(30_000)),
            2 => mixed.extend_from_slice(&text[..25_000]),
            _ => mixed.extend((0..15_000u32).map(|j| (j * j >> 4) as u8)),
        }
    }
    v.push(("noise, runs, words and sums in turn".into(), mixed));
    // Many small ones of odd lengths.
    for len in [4, 5, 15, 16, 17, 255, 256, 257, 258, 259, 1000, 4095, 4096, 4097, 65535, 65536, 65537] {
        let kind = r.below(3);
        let bytes: Vec<u8> = (0..len).map(|j| match kind { 0 => r.next() as u8, 1 => (j % 7) as u8, _ => b"abcabcabd"[j % 9] }).collect();
        v.push((format!("{} bytes ({})", len, ["noise", "sevens", "abc"][kind as usize]), bytes));
    }
    v
}

fn files(args: &[String]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack: Vec<std::path::PathBuf> = args.iter().map(Into::into).collect();
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                let mut inside: Vec<_> = rd.flatten().map(|e| e.path()).collect();
                inside.sort();
                stack.extend(inside);
            }
        } else if let Ok(bytes) = std::fs::read(&p) {
            if bytes.len() <= 64 << 20 {
                out.push((p.display().to_string(), bytes));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn flate_checks(t: &mut Tally, args: &[String]) {
    use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};
    use miniz_oxide::inflate::{decompress_to_vec, decompress_to_vec_zlib};
    let mut all = made_up();
    let given = files(args);
    println!("Packing and unpacking: {} made-up pieces, {} files", all.len(), given.len());
    all.extend(given);
    const MOST: usize = 1 << 30;

    // 1. What the library packs, at every effort it has, Theos unpacks to the same bytes.
    let mut wrong = Vec::new();
    for (name, bytes) in &all {
        for level in [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] {
            if flate::inflate(&compress_to_vec(bytes, level), MOST).as_deref() != Ok(&bytes[..]) {
                wrong.push(format!("{} (plain, effort {})", name, level));
            }
            if flate::inflate_zlib(&compress_to_vec_zlib(bytes, level), MOST).as_deref() != Ok(&bytes[..]) {
                wrong.push(format!("{} (zlib, effort {})", name, level));
            }
        }
    }
    t.ok(&format!("the library's packing unpacked by Theos, 11 efforts, plain and wrapped: {} streams the same{}", all.len() * 22, if wrong.is_empty() { String::new() } else { format!(" BUT {:?}", &wrong[..wrong.len().min(4)]) }), wrong.is_empty());

    // 2. What Theos packs is unpacked to the same bytes, by Theos and by the library.
    let mut wrong = Vec::new();
    let (mut ours, mut theirs, mut plain) = (0usize, 0usize, 0usize);
    let (mut our_time, mut their_time) = (0.0, 0.0);
    for (name, bytes) in &all {
        let at = Instant::now();
        let packed = flate::deflate(bytes);
        our_time += at.elapsed().as_secs_f64();
        let at = Instant::now();
        let by_library = compress_to_vec(bytes, 6);
        their_time += at.elapsed().as_secs_f64();
        ours += packed.len();
        theirs += by_library.len();
        plain += bytes.len();
        if flate::inflate(&packed, MOST).as_deref() != Ok(&bytes[..]) {
            wrong.push(format!("{} (Theos couldn't unpack its own)", name));
        }
        if decompress_to_vec(&packed).ok().as_deref() != Some(&bytes[..]) {
            wrong.push(format!("{} (the library couldn't unpack Theos's)", name));
        }
        let wrapped = flate::deflate_zlib(bytes);
        if decompress_to_vec_zlib(&wrapped).ok().as_deref() != Some(&bytes[..]) || flate::inflate_zlib(&wrapped, MOST).as_deref() != Ok(&bytes[..]) {
            wrong.push(format!("{} (wrapped)", name));
        }
    }
    t.ok(&format!("Theos's packing unpacked again by Theos and by the library: {} pieces{}", all.len(), if wrong.is_empty() { String::new() } else { format!(" BUT {:?}", &wrong[..wrong.len().min(4)]) }), wrong.is_empty());
    let mb = plain as f64 / 1e6;
    println!("      {:.1} MB packed to {:.2} MB by Theos ({:.1} MB a second), {:.2} MB by the library at its usual effort ({:.1} MB a second)", mb, ours as f64 / 1e6, mb / our_time, theirs as f64 / 1e6, mb / their_time);
    t.ok(&format!("as small as the library's to within 3% ({:+.2}%)", (ours as f64 / theirs as f64 - 1.0) * 100.0), ours as f64 <= theirs as f64 * 1.03);

    // 3. How quick unpacking is, beside the library.
    let packed: Vec<Vec<u8>> = all.iter().map(|(_, b)| compress_to_vec(b, 6)).collect();
    let at = Instant::now();
    let mut n = 0;
    for p in &packed {
        n += flate::inflate(p, MOST).map_or(0, |v| v.len());
    }
    let ours = at.elapsed().as_secs_f64();
    let at = Instant::now();
    for p in &packed {
        n += decompress_to_vec(p).map_or(0, |v| v.len());
    }
    let theirs = at.elapsed().as_secs_f64();
    println!("      unpacking: {:.0} MB a second, the library {:.0} ({} MB each)", mb / ours, mb / theirs, n / 2_000_000);

    // 4. The zlib wrapping: its check sum, and the check on it.
    t.ok("the check sum of nothing, of \"Wikipedia\", and of a million bytes", flate::adler32(b"") == 1 && flate::adler32(b"Wikipedia") == 0x11E6_0398 && flate::adler32(&vec![0xFF; 1_000_000]) == miniz_adler(&vec![0xFF; 1_000_000]));
    let mut bad_sum = compress_to_vec_zlib(b"The garden club newsletter", 6);
    let last = bad_sum.len() - 1;
    bad_sum[last] ^= 1;
    t.ok("a wrapped stream whose check sum is wrong is told so, with its bytes for whoever wants them anyway", flate::inflate_zlib(&bad_sum, MOST) == Err(flate::Wrong::BadSum) && flate::inflate_some(&bad_sum, true, MOST) == (b"The garden club newsletter".to_vec(), false));
    t.ok("what's wrapped is known from what isn't", flate::is_zlib(&bad_sum) && !flate::is_zlib(&compress_to_vec(&[0u8; 100], 6)) && !flate::is_zlib(&[0x78]));

    // 5. Limits and endings.
    let big = compress_to_vec(&vec![5u8; 100_000], 6);
    t.ok("more than it's allowed is refused, and what's allowed exactly isn't", flate::inflate(&big, 99_999) == Err(flate::Wrong::TooBig) && flate::inflate(&big, 100_000).is_ok());
    let words = &all.iter().find(|a| a.0.starts_with("words")).unwrap().1;
    let whole = compress_to_vec(words, 6);
    let mut cut_ok = true;
    for cut in [0, 1, 2, 3, 10, whole.len() / 2, whole.len() - 1] {
        let (got, fine) = flate::inflate_some(&whole[..cut], false, MOST);
        cut_ok &= !fine && flate::inflate(&whole[..cut], MOST) == Err(flate::Wrong::CutShort) && words.starts_with(&got);
    }
    t.ok("a stream cut short at seven places: an error each time, and what did come out is the start of the right bytes", cut_ok);
    let (half, _) = flate::inflate_some(&whole[..whole.len() / 2], false, MOST);
    t.ok(&format!("half a stream gives about half the bytes ({} of {})", half.len(), words.len()), half.len() > words.len() / 3 && half.len() < words.len() * 2 / 3);

    // 6. Damage: a bit flipped, a byte changed, bytes dropped. Never a panic, never more
    // than allowed, and for the library's own check, the same verdict as the library's.
    let mut r = Rand(99);
    let (mut tried, mut differ) = (0, Vec::new());
    for (name, bytes) in all.iter().filter(|a| a.1.len() < 70_000) {
        let good = compress_to_vec(bytes, 6);
        for _ in 0..60 {
            let mut bad = good.clone();
            match r.below(3) {
                0 if !bad.is_empty() => {
                    let at = r.below(bad.len() as u64) as usize;
                    bad[at] ^= 1 << r.below(8);
                }
                1 if !bad.is_empty() => {
                    let at = r.below(bad.len() as u64) as usize;
                    bad[at] = r.next() as u8;
                }
                _ => {
                    let at = r.below(bad.len() as u64 + 1) as usize;
                    bad.truncate(at);
                }
            }
            tried += 1;
            let ours = flate::inflate(&bad, 4 << 20);
            let theirs = miniz_oxide::inflate::decompress_to_vec_with_limit(&bad, 4 << 20);
            // (Both right, with the same bytes; or both refusing.)
            if ours.as_ref().ok() != theirs.as_ref().ok() {
                differ.push(format!("{}: Theos {:?}, the library {:?}", name, ours.as_ref().map(|v| v.len()), theirs.as_ref().map(|v| v.len()).map_err(|e| e.status)));
            }
        }
    }
    t.ok(&format!("{} damaged streams: no panic, and the same verdict and bytes as the library's{}", tried, if differ.is_empty() { String::new() } else { format!(" BUT {} differ, e.g. {:?}", differ.len(), &differ[..differ.len().min(3)]) }), differ.is_empty());
    // Pure noise as a stream.
    let mut noise_ok = true;
    for _ in 0..3000 {
        let len = r.below(600) as usize;
        let bad: Vec<u8> = (0..len).map(|_| r.next() as u8).collect();
        let ours = flate::inflate(&bad, 1 << 20);
        let theirs = miniz_oxide::inflate::decompress_to_vec_with_limit(&bad, 1 << 20);
        noise_ok &= ours.as_ref().ok() == theirs.as_ref().ok();
    }
    t.ok("3,000 streams of noise: the same verdicts as the library's", noise_ok);
}

/// A picture as the library reads it, made into Theos's pixels the way `image.rs` did.
fn library_png(bytes: &[u8]) -> Result<(usize, usize, Vec<u32>), String> {
    use zune_core::bytestream::ZCursor;
    use zune_core::options::DecoderOptions;
    use zune_core::result::DecodingResult;
    let opts = DecoderOptions::default().set_max_width(12_000).set_max_height(12_000).png_set_strip_to_8bit(true);
    let mut d = zune_png::PngDecoder::new_with_options(ZCursor::new(bytes), opts);
    d.decode_headers().map_err(|e| format!("{:?}", e))?;
    let (w, h) = d.dimensions().ok_or("no size")?;
    let data = match d.decode().map_err(|e| format!("{:?}", e))? {
        DecodingResult::U8(v) => v,
        _ => return Err("not 8 bits".into()),
    };
    let comps = d.colorspace().map(|c| c.num_components()).unwrap_or(3);
    let px = data
        .chunks_exact(comps)
        .take(w * h)
        .map(|p| {
            let (r, g, b, a) = match comps {
                1 => (p[0], p[0], p[0], 255),
                2 => (p[0], p[0], p[0], p[1]),
                3 => (p[0], p[1], p[2], 255),
                _ => (p[0], p[1], p[2], p[3]),
            };
            (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
        })
        .collect();
    Ok((w, h, px))
}

fn png_checks(t: &mut Tally, args: &[String]) {
    let all: Vec<(String, Vec<u8>)> = files(args).into_iter().filter(|f| f.0.to_lowercase().ends_with(".png")).collect();
    println!("PNG pictures: {} files", all.len());
    let (mut same, mut both_refuse, mut made_right, mut made) = (0, 0, 0, 0);
    let mut differ: Vec<String> = Vec::new();
    let mut wrong: Vec<String> = Vec::new();
    let (mut ours_time, mut theirs_time, mut pixels) = (0.0, 0.0, 0usize);
    for (name, bytes) in &all {
        let at = Instant::now();
        let ours = png::decode(bytes);
        ours_time += at.elapsed().as_secs_f64();
        let at = Instant::now();
        let theirs = library_png(bytes);
        theirs_time += at.elapsed().as_secs_f64();
        match (&ours, &theirs) {
            (Ok(o), Ok(l)) if (o.w, o.h) == (l.0, l.1) && o.px == l.2 => {
                same += 1;
                pixels += o.w * o.h;
            }
            (Err(_), Err(_)) => both_refuse += 1,
            (Ok(o), Ok(l)) => {
                let n = o.px.iter().zip(&l.2).filter(|(a, b)| a != b).count();
                let first = o.px.iter().zip(&l.2).position(|(a, b)| a != b).unwrap_or(0);
                differ.push(format!("{}: {} of {} pixels differ (the first: Theos {:08x}, the library {:08x})", name, n, o.px.len(), o.px.get(first).copied().unwrap_or(0), l.2.get(first).copied().unwrap_or(0)));
            }
            (Ok(_), Err(e)) => differ.push(format!("{}: Theos read it, the library didn't ({})", name, e)),
            (Err(e), Ok(_)) => differ.push(format!("{}: the library read it, Theos didn't ({})", name, e)),
        }
        // The pixels it was made from, where they're kept beside it.
        if let Ok(want) = std::fs::read(name.replace(".png", ".argb")) {
            made += 1;
            let (w, h) = (u32::from_le_bytes(want[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(want[4..8].try_into().unwrap()) as usize);
            let px: Vec<u32> = want[8..].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            match &ours {
                Ok(o) if (o.w, o.h) == (w, h) && o.px == px && o.opaque == px.iter().all(|p| p >> 24 == 255) => made_right += 1,
                Ok(o) => {
                    let first = o.px.iter().zip(&px).position(|(a, b)| a != b).unwrap_or(0);
                    wrong.push(format!("{}: pixel {} is {:08x}, made as {:08x}", name, first, o.px.get(first).copied().unwrap_or(0), px.get(first).copied().unwrap_or(0)));
                }
                Err(e) => wrong.push(format!("{}: {}", name, e)),
            }
        }
    }
    t.ok(&format!("the same pixels as the library's for {} pictures ({} more that neither reads){}", same, both_refuse, if differ.is_empty() { String::new() } else { format!(" BUT {} differ, e.g. {:?}", differ.len(), &differ[..differ.len().min(4)]) }), differ.is_empty() && same > 0);
    if made > 0 {
        t.ok(&format!("the pixels they were made from, for {} of {} made pictures{}", made_right, made, if wrong.is_empty() { String::new() } else { format!(": e.g. {:?}", &wrong[..wrong.len().min(4)]) }), made_right == made);
    }
    println!("      {:.1} million pixels: Theos {:.0} a second, the library {:.0} (millions)", pixels as f64 / 1e6, pixels as f64 / 1e6 / ours_time, pixels as f64 / 1e6 / theirs_time);
    // Damage: never a panic; cut short at many places, and bytes changed.
    let mut r = Rand(7);
    let mut tried = 0;
    for (_, bytes) in all.iter().filter(|f| f.1.len() < 200_000).take(300) {
        for _ in 0..12 {
            let mut bad = bytes.clone();
            if r.below(2) == 0 {
                bad.truncate(r.below(bad.len() as u64 + 1) as usize);
            } else {
                for _ in 0..1 + r.below(3) {
                    let at = r.below(bad.len() as u64) as usize;
                    bad[at] = r.next() as u8;
                }
            }
            let _ = png::decode(&bad);
            tried += 1;
        }
    }
    t.ok(&format!("{} damaged pictures: an error or a picture, never a panic", tried), true);
}

/// A photo as the library reads it, as red, green and blue.
fn library_jpeg(bytes: &[u8]) -> Result<(usize, usize, Vec<[u8; 3]>), String> {
    use zune_core::bytestream::ZCursor;
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default().set_max_width(12_000).set_max_height(12_000).jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    d.decode_headers().map_err(|e| format!("{:?}", e))?;
    let info = d.info().ok_or("no size")?;
    let data = d.decode().map_err(|e| format!("{:?}", e))?;
    let comps = d.output_colorspace().map(|c| c.num_components()).unwrap_or(3);
    let px = data.chunks_exact(comps).map(|p| if comps == 1 { [p[0]; 3] } else { [p[0], p[1], p[2]] }).collect();
    Ok((info.width as usize, info.height as usize, px))
}

/// How far two pictures are apart: the most any one colour of any pixel differs, and how
/// many pixels differ at all.
fn apart(a: &[[u8; 3]], b: &[[u8; 3]]) -> (u8, usize) {
    let mut most = 0;
    let mut count = 0;
    for (p, q) in a.iter().zip(b) {
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap_or(0);
        most = most.max(d);
        count += (d > 0) as usize;
    }
    (most, count)
}

fn jpeg_checks(t: &mut Tally, args: &[String]) {
    let all: Vec<(String, Vec<u8>)> = files(args).into_iter().filter(|f| f.0.to_lowercase().ends_with(".jpg") || f.0.to_lowercase().ends_with(".jpeg")).collect();
    println!("JPEG pictures: {} files", all.len());
    let (mut exact, mut with_reference) = (0, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut library_exact = 0;
    let (mut far_from_library, mut library_far) = (0u8, 0u8);
    let mut verdicts: Vec<String> = Vec::new();
    let (mut ours_time, mut theirs_time, mut pixels) = (0.0, 0.0, 0usize);
    let (mut shared_time, mut shared_pixels) = (0.0, 0usize);
    for (name, bytes) in &all {
        let at = Instant::now();
        let ours = jpeg::decode(bytes);
        ours_time += at.elapsed().as_secs_f64();
        let at = Instant::now();
        let theirs = library_jpeg(bytes);
        theirs_time += at.elapsed().as_secs_f64();
        let ours_rgb: Option<Vec<[u8; 3]>> = ours.as_ref().ok().map(|o| o.px.iter().map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect());
        if let Ok(o) = &ours {
            pixels += o.w * o.h;
        }
        // The same again with the work shared over the cores: the same picture.
        if let (Ok(o), true) = (&ours, pixels < 40_000_000) {
            par::set_runner(on_every_core, std::thread::available_parallelism().map_or(1, |p| p.get()));
            let at = Instant::now();
            let again = jpeg::decode(bytes);
            shared_time += at.elapsed().as_secs_f64();
            shared_pixels += o.w * o.h;
            par::set_runner(|n, f| (0..n).for_each(f), 1);
            if again.map(|a| a.px) != Ok(o.px.clone()) {
                wrong.push(format!("{}: a different picture with the work shared over the cores", name));
            }
        }
        // What the standard decoder gives, where it's kept beside the file.
        let reference = std::fs::read(name.rsplit_once('.').map_or(name.clone(), |n| format!("{}.rgb", n.0))).ok();
        if let Some(want) = &reference {
            with_reference += 1;
            let (w, h) = (u32::from_le_bytes(want[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(want[4..8].try_into().unwrap()) as usize);
            let px: Vec<[u8; 3]> = want[8..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            match (&ours, &ours_rgb) {
                (Ok(o), Some(rgb)) if (o.w, o.h) == (w, h) => {
                    let (most, count) = apart(rgb, &px);
                    if count == 0 {
                        exact += 1;
                    } else {
                        let first = rgb.iter().zip(&px).position(|(a, b)| a != b).unwrap_or(0);
                        wrong.push(format!("{}: {} of {} pixels differ, by up to {} (the first at {},{}: {:?}, the standard {:?})", name, count, px.len(), most, first % w, first / w, rgb[first], px[first]));
                    }
                }
                (Ok(o), _) => wrong.push(format!("{}: {} by {}, the standard {} by {}", name, o.w, o.h, w, h)),
                (Err(e), _) => wrong.push(format!("{}: {}", name, e)),
            }
            if let Ok(l) = &theirs {
                let (most, count) = apart(&l.2, &px);
                library_exact += (count == 0) as usize;
                library_far = library_far.max(most);
            }
        }
        match (&ours_rgb, &theirs) {
            (Some(rgb), Ok(l)) => {
                let (most, count) = apart(rgb, &l.2);
                if count > 0 {
                    let w = ours.as_ref().map_or(1, |o| o.w);
                    let first = rgb.iter().zip(&l.2).position(|(a, b)| a != b).unwrap_or(0);
                    verdicts.push(format!("{}: {} of {} pixels differ from the library's, by up to {}, from row {} of {} on", name, count, rgb.len(), most, first / w, rgb.len() / w));
                }
                far_from_library = far_from_library.max(most);
            }
            (None, Err(_)) => {}
            (Some(_), Err(e)) => verdicts.push(format!("{}: Theos reads it, the library doesn't ({})", name, e)),
            (None, Ok(_)) => verdicts.push(format!("{}: the library reads it, Theos doesn't ({})", name, ours.as_ref().err().unwrap())),
        }
    }
    if with_reference > 0 {
        t.ok(&format!("the standard decoder's pixels exactly, for {} of {} pictures{}", exact, with_reference, if wrong.is_empty() { String::new() } else { format!(": e.g. {:#?}", &wrong[..wrong.len().min(6)]) }), exact == with_reference);
        println!("      (the library Theos used gives them exactly for {} of {}, and is up to {} away from them)", library_exact, with_reference, library_far);
    } else {
        t.ok(&format!("with the work shared over the cores, the same pictures{}", if wrong.is_empty() { String::new() } else { format!(": {:?}", &wrong[..wrong.len().min(3)]) }), wrong.is_empty());
    }
    println!("      Theos and the library are up to {} apart in any colour of any pixel", far_from_library);
    for v in verdicts.iter().take(8) {
        println!("      {}", v);
    }
    let mp = pixels as f64 / 1e6;
    println!("      {:.1} million pixels: Theos {:.1} a second on one core, {:.1} on all; the library {:.1} (millions)", mp, mp / ours_time, shared_pixels as f64 / 1e6 / shared_time.max(1e-9), mp / theirs_time);
    // Read smaller: libjpeg's pixels at 1, 2 and 4 eighths of the size, where
    // `make_jpeg_small.py` has kept them beside the picture.
    let (mut small_same, mut small_tried) = (0, 0);
    let mut small_wrong: Vec<String> = Vec::new();
    let (mut whole_time, mut eighth_time, mut big_pixels) = (0.0, 0.0, 0usize);
    for (name, bytes) in &all {
        let stem = name.rsplit_once('.').map_or(name.clone(), |n| n.0.to_string());
        for e in [1usize, 2, 4] {
            let Ok(want) = std::fs::read(format!("{}.e{}.rgb", stem, e)) else { continue };
            small_tried += 1;
            let (w, h) = (u32::from_le_bytes(want[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(want[4..8].try_into().unwrap()) as usize);
            let px: Vec<[u8; 3]> = want[8..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            match jpeg::decode_scaled(bytes, e) {
                Ok(img) if (img.w, img.h) == (w, h) => {
                    let rgb: Vec<[u8; 3]> = img.px.iter().map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
                    let (most, count) = apart(&rgb, &px);
                    if count == 0 {
                        small_same += 1;
                    } else {
                        let first = rgb.iter().zip(&px).position(|(a, b)| a != b).unwrap_or(0);
                        small_wrong.push(format!("{} at {}/8: {} of {} pixels differ, by up to {} (the first at {},{})", name, e, count, px.len(), most, first % w, first / w));
                    }
                }
                Ok(img) => small_wrong.push(format!("{} at {}/8: {} by {}, libjpeg {} by {}", name, e, img.w, img.h, w, h)),
                Err(err) => small_wrong.push(format!("{} at {}/8: {}", name, e, err)),
            }
        }
        // How much quicker an eighth is, on the big ones.
        if let Some(i) = jpeg::info(bytes).filter(|i| i.w * i.h >= 1_000_000) {
            let at = Instant::now();
            let _ = jpeg::decode(bytes);
            whole_time += at.elapsed().as_secs_f64();
            let at = Instant::now();
            let _ = jpeg::decode_scaled(bytes, 1);
            eighth_time += at.elapsed().as_secs_f64();
            big_pixels += i.w * i.h;
        }
    }
    if small_tried > 0 {
        t.ok(&format!("read at 1, 2 and 4 eighths of the size, libjpeg's pixels exactly, for {} of {}{}", small_same, small_tried, if small_wrong.is_empty() { String::new() } else { format!(": e.g. {:#?}", &small_wrong[..small_wrong.len().min(400)]) }), small_same == small_tried);
    }
    if big_pixels > 0 {
        println!("      photos of a million pixels or more ({:.1} million pixels): whole {:.0} ms, at an eighth {:.0} ms", big_pixels as f64 / 1e6, whole_time * 1000.0, eighth_time * 1000.0);
    }
    // Damage: never a panic.
    let mut r = Rand(11);
    let mut tried = 0;
    for (_, bytes) in all.iter().filter(|f| f.1.len() < 300_000).take(200) {
        for _ in 0..10 {
            let mut bad = bytes.clone();
            if r.below(2) == 0 {
                bad.truncate(r.below(bad.len() as u64 + 1) as usize);
            } else {
                for _ in 0..1 + r.below(4) {
                    let at = r.below(bad.len() as u64) as usize;
                    bad[at] = r.next() as u8;
                }
            }
            let _ = jpeg::decode(&bad);
            let _ = jpeg::decode_scaled(&bad, [1, 2, 4][tried % 3]);
            let _ = jpeg::info(&bad);
            tried += 1;
        }
    }
    t.ok(&format!("{} damaged pictures: an error or a picture, never a panic", tried), true);
}

/// How true a picture is to another, in decibels (the higher the truer; 99 when the same).
fn psnr(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    let mut sum = 0u64;
    for (p, q) in a.iter().zip(b) {
        for k in 0..3 {
            let d = p[k] as i64 - q[k] as i64;
            sum += (d * d) as u64;
        }
    }
    if sum == 0 {
        return 99.0;
    }
    10.0 * (255.0f64 * 255.0 / (sum as f64 / (a.len() * 3) as f64)).log10()
}

fn jpegout_checks(t: &mut Tally, args: &[String]) {
    // The pictures: NAME.rgb, each with the qualities there's a reference file for.
    let mut pictures: Vec<(String, usize, usize, Vec<u32>, Vec<(u8, Vec<u8>)>)> = Vec::new();
    let mut folders: Vec<std::path::PathBuf> = args.iter().map(std::path::PathBuf::from).collect();
    while let Some(folder) = folders.pop() {
        let Ok(list) = std::fs::read_dir(&folder) else { continue };
        let mut names: Vec<std::path::PathBuf> = list.flatten().map(|e| e.path()).collect();
        names.sort();
        for path in &names {
            if path.is_dir() {
                folders.push(path.clone());
            } else if path.extension().is_some_and(|e| e == "rgb") {
                let Ok(raw) = std::fs::read(path) else { continue };
                let (w, h) = (u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize);
                let px: Vec<u32> = raw[8..].chunks_exact(3).map(|c| argb(255, c[0], c[1], c[2])).collect();
                let stem = path.with_extension("").to_string_lossy().into_owned();
                let mut refs = Vec::new();
                for q in 1..=100u8 {
                    if let Ok(bytes) = std::fs::read(format!("{}.q{}.jpg", stem, q)) {
                        refs.push((q, bytes));
                    }
                }
                if px.len() == w * h {
                    pictures.push((stem, w, h, px, refs));
                }
            }
        }
    }
    println!("JPEG writing: {} pictures", pictures.len());
    let rgb_of = |px: &[u32]| -> Vec<[u8; 3]> { px.iter().map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect() };
    let (mut same, mut tried) = (0, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut shared_wrong = 0;
    let (mut read_back, mut read_wrong) = (0, 0);
    let mut library_reads_differently = 0u8;
    for (name, w, h, px, refs) in &pictures {
        let img = image::Image { w: *w, h: *h, px: px.clone(), opaque: true };
        for (q, want) in refs {
            tried += 1;
            let ours = match jpegout::encode(&img, *q) {
                Ok(o) => o,
                Err(e) => {
                    wrong.push(format!("{} at {}: {}", name, q, e));
                    continue;
                }
            };
            if &ours == want {
                same += 1;
            } else {
                let first = ours.iter().zip(want).position(|(a, b)| a != b).unwrap_or(ours.len().min(want.len()));
                let pixels = match (jpeg::decode(&ours), jpeg::decode(want)) {
                    (Ok(a), Ok(b)) if a.px == b.px => "the same pixels".to_string(),
                    (Ok(a), Ok(b)) => format!("pixels up to {} apart", apart(&rgb_of(&a.px), &rgb_of(&b.px)).0),
                    (a, _) => format!("Theos's file read back: {:?}", a.err()),
                };
                wrong.push(format!("{} at {}: {} bytes, the standard {}, the first difference at byte {}; {}", name, q, ours.len(), want.len(), first, pixels));
            }
            // The same file with the work shared over the cores.
            par::set_runner(on_every_core, std::thread::available_parallelism().map_or(1, |p| p.get()));
            shared_wrong += (jpegout::encode(&img, *q).ok().as_ref() != Some(&ours)) as usize;
            par::set_runner(|n, f| (0..n).for_each(f), 1);
            // Read back: by Theos and by the library, the same picture.
            read_back += 1;
            match (jpeg::decode(&ours), library_jpeg(&ours)) {
                (Ok(a), Ok(b)) if (a.w, a.h) == (*w, *h) && (b.0, b.1) == (*w, *h) => library_reads_differently = library_reads_differently.max(apart(&rgb_of(&a.px), &b.2).0),
                _ => read_wrong += 1,
            }
        }
    }
    t.ok(&format!("the standard encoder's file, byte for byte, for {} of {} files{}", same, tried, if wrong.is_empty() { String::new() } else { format!(": e.g. {:#?}", &wrong[..wrong.len().min(8)]) }), same == tried && tried > 0);
    t.ok(&format!("the same files with the work shared over the cores ({} differ)", shared_wrong), shared_wrong == 0);
    t.ok(&format!("{} of Theos's files read back by Theos and by the library, to the right size ({} not; the two readers up to {} apart)", read_back, read_wrong, library_reads_differently), read_wrong == 0 && library_reads_differently == 0);

    // Beside the library Theos used, at the qualities Theos saves at: how small, how true to
    // the picture, how quick; colour photos and black-and-white ones apart (Theos writes
    // the second as brightness alone, the library as three colours).
    for (q, grey) in [(85u8, false), (92, false), (85, true), (92, true)] {
        let (mut ours_bytes, mut theirs_bytes) = (0usize, 0usize);
        let (mut ours_true, mut theirs_true, mut n) = (0.0, 0.0, 0);
        let (mut ours_time, mut shared_time, mut theirs_time, mut pixels) = (0.0, 0.0, 0.0, 0usize);
        for (_, w, h, px, _) in pictures.iter().filter(|p| p.1 * p.2 >= 50_000 && p.3.iter().all(|&c| (c >> 8) & 0xFFFF == c & 0xFFFF) == grey) {
            let img = image::Image { w: *w, h: *h, px: px.clone(), opaque: true };
            let at = Instant::now();
            let Ok(ours) = jpegout::encode(&img, q) else { continue };
            ours_time += at.elapsed().as_secs_f64();
            par::set_runner(on_every_core, std::thread::available_parallelism().map_or(1, |p| p.get()));
            let at = Instant::now();
            let _ = jpegout::encode(&img, q);
            shared_time += at.elapsed().as_secs_f64();
            par::set_runner(|n, f| (0..n).for_each(f), 1);
            let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
            let mut theirs = Vec::new();
            let at = Instant::now();
            jpeg_encoder::Encoder::new(&mut theirs, q).encode(&bytes, *w as u16, *h as u16, jpeg_encoder::ColorType::Bgra).unwrap();
            theirs_time += at.elapsed().as_secs_f64();
            pixels += w * h;
            ours_bytes += ours.len();
            theirs_bytes += theirs.len();
            let original = rgb_of(px);
            if let (Ok(a), Ok(b)) = (library_jpeg(&ours), library_jpeg(&theirs)) {
                ours_true += psnr(&a.2, &original);
                theirs_true += psnr(&b.2, &original);
                n += 1;
            }
        }
        if n > 0 {
            let mp = pixels as f64 / 1e6;
            println!(
                "      {} at quality {}: Theos's files {:.1}% of the library's size ({} and {} bytes); as true to the picture: {:.2} dB and {:.2} dB; {:.1} million pixels a second on one core, {:.1} on all; the library {:.1}",
                if grey { "black and white" } else { "colour" },
                q,
                ours_bytes as f64 * 100.0 / theirs_bytes as f64,
                ours_bytes,
                theirs_bytes,
                ours_true / n as f64,
                theirs_true / n as f64,
                mp / ours_time,
                mp / shared_time,
                mp / theirs_time
            );
        }
    }
}

/// The library's check sum, by way of what it writes at the end of a wrapped stream.
fn miniz_adler(bytes: &[u8]) -> u32 {
    let z = miniz_oxide::deflate::compress_to_vec_zlib(bytes, 1);
    u32::from_be_bytes(z[z.len() - 4..].try_into().unwrap())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let which = args.first().map(String::as_str).unwrap_or("all");
    let rest = if args.is_empty() { &args[..] } else { &args[1..] };
    let mut t = Tally { checks: 0, failed: 0 };
    if matches!(which, "all" | "flate") {
        flate_checks(&mut t, rest);
    }
    if matches!(which, "all" | "png") {
        png_checks(&mut t, rest);
    }
    if matches!(which, "all" | "jpeg") {
        jpeg_checks(&mut t, rest);
    }
    if matches!(which, "all" | "jpegout") {
        jpegout_checks(&mut t, rest);
    }
    // (For measuring with a profiler: Theos's reader alone, a few times over.)
    // (For looking into a difference: Theos's reading of one picture at so many eighths.)
    if which == "jpegsmall" {
        let bytes = std::fs::read(&rest[0]).unwrap();
        let e: usize = rest[1].parse().unwrap();
        let img = jpeg::decode_scaled(&bytes, e).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(&(img.w as u32).to_le_bytes());
        out.extend_from_slice(&(img.h as u32).to_le_bytes());
        for p in &img.px {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(&rest[2], out).unwrap();
        return;
    }
    if which == "jpegspeed" {
        let all = files(rest);
        let at = Instant::now();
        let mut pixels = 0;
        for _ in 0..1 {
            for (_, bytes) in &all {
                if let Ok(i) = jpeg::decode(bytes) {
                    pixels += i.w * i.h;
                }
            }
        }
        println!("{:.1} million pixels a second", pixels as f64 / 1e6 / at.elapsed().as_secs_f64());
        return;
    }
    if which == "jpegoutspeed" {
        let all = files(rest);
        let at = Instant::now();
        let mut pixels = 0;
        let mut spent = 0.0;
        for (_, bytes) in &all {
            if let Ok(i) = jpeg::decode(bytes) {
                let at = Instant::now();
                let _ = jpegout::encode(&i, 92);
                let _ = jpegout::encode(&i, 85);
                spent += at.elapsed().as_secs_f64();
                pixels += 2 * i.w * i.h;
            }
        }
        println!("{:.1} million pixels a second ({:.1} s in all)", pixels as f64 / 1e6 / spent, at.elapsed().as_secs_f64());
        return;
    }
    println!("{} checks, {} failed", t.checks, t.failed);
    if t.failed > 0 {
        std::process::exit(1);
    }
}
