//! zimtest: Theos's ZIM reader (apps/docs/src/zim.rs), xz decoder (src/xz.rs) and zstd
//! unpacker (src/zstd.rs) on the computer they're made on.
//!
//!   cargo run --release --target <this computer> -- file.zim [search words]
//!       the file's metadata, main page, a title search, and every article and picture read
//!   cargo run --release --target <this computer> -- xz file.xz original
//!       an xz file decoded and compared with the original
//!   cargo run --release --target <this computer> -- file.zim --dump C/Paris
//!       one entry's content, to standard output
//!   cargo run --release --target <this computer> -- topics file.zim...
//!       which of Discover's topics' articles (apps/docs/src/topics.rs) each file has
//!   cargo run --release --target <this computer> -- quiz file.zim...
//!       Discover's quiz and fact (apps/docs/src/discover.rs) for every topic article: how
//!       many have a quiz, every question written out to check by eye
//!   cargo run --release --target <this computer> -- zstd files-or-folders...
//!       every zstd cluster of each .zim, and each .zst file, unpacked by Theos and by the
//!       `ruzstd` library it took the place of: the same bytes (and a .zst file the same as
//!       the file it was made from, where that's beside it); how quick; damaged ones never
//!       a stop

extern crate alloc;

macro_rules! kprintln {
    ($($t:tt)*) => { println!($($t)*) };
}

#[path = "../../../src/math/rand.rs"]
pub mod math_rand;
#[path = "../../../src/math/check.rs"]
#[allow(dead_code)]
pub mod math_check;
/// (What the shared files reach as `crate::math::rand` and `crate::math::check`.)
mod math {
    pub use super::math_check as check;
    pub use super::math_rand as rand;
}
#[path = "../../../src/xz.rs"]
mod xz;
#[path = "../../../src/zstd.rs"]
mod zstd;
#[path = "../../../apps/docs/src/zim.rs"]
#[allow(dead_code)]
mod zim;
#[path = "../../../apps/docs/src/topics.rs"]
#[allow(dead_code)]
mod topics;
#[path = "../../../src/html.rs"]
#[allow(dead_code)]
mod html;
#[path = "../../../apps/docs/src/discover.rs"]
#[allow(dead_code)]
mod discover;

use std::io::{Read, Seek, SeekFrom};

struct File(std::fs::File);

impl zim::At for File {
    fn at(&mut self, off: u64, len: usize) -> Option<Vec<u8>> {
        if std::env::var("ZIMTEST_TRACE").is_ok() && len > 4096 {
            eprintln!("read {off} {len}");
        }
        self.0.seek(SeekFrom::Start(off)).ok()?;
        let mut v = Vec::new();
        (&mut self.0).take(len as u64).read_to_end(&mut v).ok()?;
        Some(v)
    }
}

/// Every zstd cluster's packed bytes in a ZIM file.
fn zim_clusters(path: &std::path::Path) -> Vec<Vec<u8>> {
    let Ok(mut f) = std::fs::File::open(path) else { return Vec::new() };
    let mut head = [0u8; 80];
    if f.read_exact(&mut head).is_err() || u32::from_le_bytes(head[0..4].try_into().unwrap()) != 0x044D_495A {
        return Vec::new();
    }
    let count = u32::from_le_bytes(head[28..32].try_into().unwrap()) as usize;
    let at = u64::from_le_bytes(head[48..56].try_into().unwrap());
    let end = u64::from_le_bytes(head[72..80].try_into().unwrap());
    let mut ptrs = vec![0u8; count * 8];
    f.seek(SeekFrom::Start(at)).unwrap();
    f.read_exact(&mut ptrs).unwrap();
    let ptr = |i: usize| u64::from_le_bytes(ptrs[i * 8..i * 8 + 8].try_into().unwrap());
    let mut out = Vec::new();
    for i in 0..count {
        let (s, e) = (ptr(i), if i + 1 < count { ptr(i + 1) } else { end });
        if e <= s || e - s > 64 << 20 {
            continue;
        }
        let mut b = vec![0u8; (e - s) as usize];
        f.seek(SeekFrom::Start(s)).unwrap();
        if f.read_exact(&mut b).is_ok() && b[0] & 15 == 5 {
            out.push(b[1..].to_vec());
        }
    }
    out
}

fn library_zstd(data: &[u8]) -> Option<Vec<u8>> {
    use ruzstd::io::Read;
    let mut src = data;
    let mut out = Vec::new();
    // (Each frame in turn, as Theos reads them.)
    while !src.is_empty() {
        let mut dec = ruzstd::decoding::StreamingDecoder::new(&mut src).ok()?;
        dec.read_to_end(&mut out).ok()?;
    }
    Some(out)
}

fn zstd_checks(args: &[String]) {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut todo: Vec<std::path::PathBuf> = args.iter().map(std::path::PathBuf::from).collect();
    while let Some(p) = todo.pop() {
        if p.is_dir() {
            todo.extend(std::fs::read_dir(&p).unwrap().flatten().map(|e| e.path()));
        } else if p.extension().is_some_and(|e| e == "zim" || e == "zst") {
            files.push(p);
        }
    }
    files.sort();
    let (mut streams, mut same, mut bytes) = (0usize, 0usize, 0usize);
    let (mut ours_t, mut theirs_t) = (0.0f64, 0.0f64);
    let mut wrong: Vec<String> = Vec::new();
    let mut samples: Vec<Vec<u8>> = Vec::new();
    for path in &files {
        let packed: Vec<Vec<u8>> = if path.extension().is_some_and(|e| e == "zim") { zim_clusters(path) } else { vec![std::fs::read(path).unwrap()] };
        // (The file it was made from: its name with endings taken off until one is there.)
        let original = if path.extension().is_some_and(|e| e == "zst") {
            let mut p = path.with_extension("");
            loop {
                if p.is_file() {
                    break std::fs::read(&p).ok();
                }
                if p.extension().is_none() {
                    break None;
                }
                p = p.with_extension("");
            }
        } else {
            None
        };
        for (k, p) in packed.iter().enumerate() {
            streams += 1;
            let t = std::time::Instant::now();
            let ours = zstd::decompress(p, 1 << 30);
            ours_t += t.elapsed().as_secs_f64();
            let t = std::time::Instant::now();
            let theirs = library_zstd(p);
            theirs_t += t.elapsed().as_secs_f64();
            let want = original.clone().or(theirs.clone());
            match (&ours, &want) {
                (Ok(a), Some(b)) if a == b => {
                    same += 1;
                    bytes += a.len();
                }
                (Ok(a), Some(b)) => wrong.push(format!("{} #{}: {} bytes, want {}, first different at {}", path.display(), k, a.len(), b.len(), a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len())))),
                (Err(e), Some(_)) => wrong.push(format!("{} #{}: Theos says {:?}", path.display(), k, e)),
                (Ok(_), None) => wrong.push(format!("{} #{}: Theos reads it, the library doesn't", path.display(), k)),
                (Err(_), None) => same += 1,
            }
            if p.len() < 400_000 && samples.len() < 400 && k % 7 == 0 {
                samples.push(p.clone());
            }
        }
    }
    let ok = wrong.is_empty();
    println!("{}  {} zstd streams from {} files: the same {} times ({:.1} MB unpacked){}", if ok { "ok   " } else { "FAIL " }, streams, files.len(), same, bytes as f64 / 1e6, if ok { String::new() } else { format!(": e.g. {:#?}", &wrong[..wrong.len().min(8)]) });
    println!("      unpacking: Theos {:.0} MB a second, the library {:.0}", bytes as f64 / 1e6 / ours_t.max(1e-9), bytes as f64 / 1e6 / theirs_t.max(1e-9));
    // Damaged: never a stop.
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let (mut tried, mut stopped) = (0, 0);
    for p in &samples {
        for k in 0..25 {
            let mut bad = p.clone();
            if k % 2 == 0 {
                let n = (next() % bad.len() as u64) as usize;
                bad.truncate(n);
            } else {
                for _ in 0..1 + next() % 4 {
                    let at = (next() % bad.len() as u64) as usize;
                    bad[at] = next() as u8;
                }
            }
            tried += 1;
            if std::panic::catch_unwind(|| zstd::decompress(&bad, 64 << 20)).is_err() {
                stopped += 1;
            }
        }
    }
    println!("{}  {} damaged streams: an answer or an error, never a stop ({} stopped)", if stopped == 0 { "ok   " } else { "FAIL " }, tried, stopped);
    if !ok || stopped > 0 {
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("zstd") {
        zstd_checks(&args[2..]);
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("quiz") {
        for path in &args[2..] {
            let mut f = File(std::fs::File::open(path).unwrap());
            let mut z = zim::Zim::open(&mut f).unwrap();
            let (mut with, mut all, mut questions, mut numbers, mut facts) = (0, 0, 0, 0, 0);
            for t in &topics::TOPICS {
                for title in t.titles {
                    let Some(e) = z.article(&mut f, title) else { continue };
                    let Some((_, html)) = z.content(&mut f, e) else { continue };
                    let doc = html::parse(&String::from_utf8_lossy(&html));
                    all += 1;
                    facts += discover::fact(&doc).is_some() as usize;
                    let Some(q) = discover::make_quiz(&doc, title, e as u64 * 7 + 1, t.titles) else {
                        println!("  no quiz: {}", title);
                        continue;
                    };
                    with += 1;
                    for qn in &q.questions {
                        questions += 1;
                        numbers += qn.choices[qn.right].chars().all(|c| c.is_ascii_digit()) as usize;
                        println!("  [{}] {}_____{}", title, qn.before, qn.after);
                        println!("        {:?} (right: {})", qn.choices, qn.right + 1);
                    }
                }
            }
            println!("{}: {} of {} articles have a quiz ({} questions, {} about numbers); {} have a fact", path, with, all, questions, numbers, facts);
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("topics") {
        for path in &args[2..] {
            let mut f = File(std::fs::File::open(path).unwrap());
            let mut z = zim::Zim::open(&mut f).unwrap();
            let (mut found, mut all) = (0, 0);
            for t in &topics::TOPICS {
                let missing: Vec<&str> = t.titles.iter().copied().filter(|title| z.article(&mut f, title).is_none()).collect();
                found += t.titles.len() - missing.len();
                all += t.titles.len();
                println!("  {:<14} {:>2} of {:>2}{}", t.name, t.titles.len() - missing.len(), t.titles.len(), if missing.is_empty() { String::new() } else { format!("   not there: {}", missing.join(", ")) });
            }
            println!("{}: {} of {} articles", path, found, all);
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("xz") {
        let packed = std::fs::read(&args[2]).unwrap();
        let want = std::fs::read(&args[3]).unwrap();
        let t = std::time::Instant::now();
        match xz::decompress(&packed, want.len()) {
            Some(got) if got == want => println!("ok    {} ({} bytes, {:?})", args[2], got.len(), t.elapsed()),
            Some(got) => {
                let at = got.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
                println!("FAIL  {}: {} bytes, want {}, first difference at {}", args[2], got.len(), want.len(), at);
                std::process::exit(1);
            }
            None => {
                println!("FAIL  {}: couldn't be decoded", args[2]);
                std::process::exit(1);
            }
        }
        return;
    }
    let mut f = File(std::fs::File::open(&args[1]).unwrap());
    let mut z = zim::Zim::open(&mut f).unwrap();
    if args.get(2).map(|s| s.as_str()) == Some("--dump") {
        // One entry's content to standard output: --dump C/Paris
        let (ns, url) = args[3].split_once('/').unwrap();
        let i = z.find(&mut f, ns.as_bytes()[0], url).expect("not found");
        let (_, d) = z.content(&mut f, i).unwrap();
        use std::io::Write;
        std::io::stdout().write_all(&d).unwrap();
        return;
    }
    for m in ["Title", "Description", "Language", "Date", "Creator"] {
        println!("{m}: {:?}", z.meta(&mut f, m));
    }
    let main = z.main_page(&mut f).expect("no main page");
    let e = z.entry(&mut f, main).unwrap();
    let (mime, html) = z.content(&mut f, main).unwrap();
    println!("main page: {} {:?} ({}, {} bytes)", e.ns as char, e.url, mime, html.len());
    let q = args.get(2).cloned().unwrap_or_else(|| String::from("ra"));
    let t = std::time::Instant::now();
    let found = z.search(&mut f, &q, 12);
    println!("search {:?} ({:?}):", q, t.elapsed());
    for (i, title) in &found {
        let e = z.entry(&mut f, *i).unwrap();
        println!("    {title}  ->  {}", e.url);
    }
    // Everything readable? (Big files only with --all: it takes a while.)
    if z.entries > 20000 && !args.iter().any(|a| a == "--all") {
        return;
    }
    let (mut articles, mut pictures, mut bytes, mut bad) = (0, 0, 0usize, 0);
    let t = std::time::Instant::now();
    for i in 0..z.entries {
        let e = z.entry(&mut f, i).unwrap();
        if let zim::Kind::Blob { mime, .. } = e.kind {
            let m = String::from(z.mime(mime));
            match z.content(&mut f, i) {
                Some((_, d)) => {
                    bytes += d.len();
                    if m.starts_with("text/html") {
                        articles += 1;
                        if !String::from_utf8_lossy(&d[..d.len().min(400)]).to_lowercase().contains("<html") {
                            println!("odd article {}: {:?}", e.url, String::from_utf8_lossy(&d[..d.len().min(80)]));
                        }
                    } else if m.starts_with("image/") {
                        pictures += 1;
                    }
                }
                None => {
                    println!("FAIL  can't read {} {:?}", e.ns as char, e.url);
                    bad += 1;
                }
            }
        }
        // Every path must be found by binary search.
        if z.find(&mut f, e.ns, &e.url) != Some(i) {
            println!("FAIL  {} {:?} not found by path", e.ns as char, e.url);
            bad += 1;
        }
    }
    println!("{articles} articles, {pictures} pictures, {bytes} bytes read in {:?}; {bad} problems", t.elapsed());
    if bad > 0 {
        std::process::exit(1);
    }
}
