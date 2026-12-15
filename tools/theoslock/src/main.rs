//! theoslock: Theos's locked files (`.locked`) opened and made on another computer, with
//! the same code Theos runs (src/lock.rs on the mathematics core's ChaCha20-Poly1305,
//! BLAKE2b and Argon2id). So nothing locked on Theos needs Theos to be opened again:
//! this builds wherever Rust does, and docs/encryption.md lays the format out for anyone
//! who'd rather write their own.
//!
//!     theoslock unlock FILE.locked [FOLDER]   asks the passphrase; writes the file under
//!                                             its own name beside it (or into FOLDER)
//!     theoslock lock FILE [--quick|--strong]  asks a passphrase twice; writes FILE.locked
//!     theoslock about FILE.locked             what opens it, how it's locked, its size
//!     theoslock check                         the format's checks (as `cargo test` would)
//!     theoslock speed                         how quickly this computer locks and unlocks
//!
//! `--key-file K` opens (or locks) with 32 bytes kept in a file, instead of a passphrase;
//! `--passphrase-file P` takes the passphrase from a file's first line (for scripts).
//!
//! Build: cargo build --release --target <this computer>

extern crate alloc;

#[path = "../../../src/math/mod.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../../src/lock.rs"]
#[allow(dead_code)]
mod lock;

mod checks;

use lock::{About, How, Kind, Secret, What, Why, HEADER_MOST};
use std::fs::File;
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Bytes nobody can guess, from the system this runs on.
pub fn random(out: &mut [u8]) {
    #[cfg(unix)]
    {
        File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).expect("this system's /dev/urandom can't be read");
    }
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(algorithm: *mut core::ffi::c_void, buffer: *mut u8, count: u32, flags: u32) -> i32;
        }
        // (2: the system's preferred generator.)
        for piece in out.chunks_mut(1 << 20) {
            let status = unsafe { BCryptGenRandom(core::ptr::null_mut(), piece.as_mut_ptr(), piece.len() as u32, 2) };
            assert!(status >= 0, "Windows gave no random numbers");
        }
    }
}

/// Work spread over this computer's cores (pieces of a file are locked and unlocked
/// several at once: `math::par`).
fn spread(n: usize, f: &(dyn Fn(usize) + Sync)) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..math::par::threads().min(n) {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if k >= n {
                    break;
                }
                f(k);
            });
        }
    });
}

fn fail(why: &str) -> ! {
    eprintln!("theoslock: {}", why);
    std::process::exit(1)
}

/// A line typed without showing on the screen, where the terminal can do that.
fn typed(prompt: &str) -> String {
    eprint!("{}", prompt);
    let _ = std::io::stderr().flush();
    let hide = cfg!(unix) && std::process::Command::new("stty").arg("-echo").status().map(|s| s.success()).unwrap_or(false);
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    if hide {
        let _ = std::process::Command::new("stty").arg("echo").status();
        eprintln!();
    }
    String::from(line.trim_end_matches(['\r', '\n']))
}

struct Options {
    files: Vec<String>,
    cost: math::argon2::Cost,
    key_file: Option<String>,
    passphrase_file: Option<String>,
}

fn options(args: &[String]) -> Options {
    let mut o = Options { files: Vec::new(), cost: lock::STANDARD, key_file: None, passphrase_file: None };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => o.cost = lock::QUICK,
            "--strong" => o.cost = lock::STRONG,
            "--key-file" => o.key_file = Some(it.next().unwrap_or_else(|| fail("--key-file needs a file")).clone()),
            "--passphrase-file" => o.passphrase_file = Some(it.next().unwrap_or_else(|| fail("--passphrase-file needs a file")).clone()),
            _ => o.files.push(a.clone()),
        }
    }
    o
}

/// What was given to open or lock with: a key from a file, or a passphrase (from a file,
/// or typed).
enum Given {
    Key([u8; 32]),
    Words(String),
}

impl Given {
    fn secret(&self) -> Secret<'_> {
        match self {
            Given::Key(k) => Secret::Key(k),
            Given::Words(w) => Secret::Passphrase(w),
        }
    }
}

fn given(o: &Options, twice: bool) -> Given {
    if let Some(path) = &o.key_file {
        let bytes = std::fs::read(path).unwrap_or_else(|e| fail(&format!("{}: {}", path, e)));
        // (Thirty-two bytes as they are, or sixty-four letters of hexadecimal.)
        let text: String = String::from_utf8_lossy(&bytes).chars().filter(|c| !c.is_whitespace()).collect();
        let mut key = [0u8; 32];
        if bytes.len() == 32 {
            key.copy_from_slice(&bytes);
        } else if text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit()) {
            for (k, b) in key.iter_mut().enumerate() {
                *b = u8::from_str_radix(&text[2 * k..2 * k + 2], 16).unwrap();
            }
        } else {
            fail("a key file is 32 bytes, or 64 letters of hexadecimal");
        }
        return Given::Key(key);
    }
    if let Some(path) = &o.passphrase_file {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(&format!("{}: {}", path, e)));
        return Given::Words(String::from(text.lines().next().unwrap_or("")));
    }
    let words = typed("Passphrase: ");
    if twice {
        if words.is_empty() {
            fail("no passphrase given");
        }
        if typed("Again: ") != words {
            fail("the two weren't the same; nothing was locked");
        }
    }
    Given::Words(words)
}

fn why(w: Why) -> &'static str {
    match w {
        Why::NotLocked => "this isn't a file locked by Theos",
        Why::Newer => "this was locked by a newer Theos, in a way this tool doesn't know",
        Why::WrongSecret => "that doesn't open it",
        Why::Damaged => "it's been changed or cut short since it was locked; nothing was written",
        Why::NoMemory => "there isn't the memory to try the passphrase",
    }
}

/// A name in `folder` that isn't taken: "Letter.txt", "Letter (2).txt", ...
fn free_name(folder: &Path, name: &str) -> PathBuf {
    // (Only the last part of a name is ever used: a locked file can't say where to write.)
    let name = name.rsplit(['/', '\\']).next().filter(|n| !n.is_empty() && *n != "." && *n != "..").unwrap_or("unlocked");
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(k) if k > 0 => (&name[..k], &name[k..]),
        _ => (name, ""),
    };
    (2..).map(|k| folder.join(format!("{} ({}){}", stem, k, ext))).find(|p| !p.exists()).unwrap()
}

fn head_of(path: &str) -> (File, u64, Vec<u8>) {
    let mut f = File::open(path).unwrap_or_else(|e| fail(&format!("{}: {}", path, e)));
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = vec![0u8; len.min(HEADER_MOST as u64) as usize];
    f.read_exact(&mut head).unwrap_or_else(|e| fail(&format!("{}: {}", path, e)));
    (f, len, head)
}

fn unlock(o: &Options) {
    let Some(path) = o.files.first() else { fail("unlock which file?") };
    let (mut f, len, head) = head_of(path);
    if !lock::is_locked(&head) {
        fail(why(Why::NotLocked));
    }
    let secret = given(o, false);
    let opener = lock::open(&head, &secret.secret(), &mut |_| true).unwrap_or_else(|w| fail(why(w)));
    let (pieces, plain_len) = opener.pieces(len).unwrap_or_else(|w| fail(why(w)));
    let folder = match o.files.get(1) {
        Some(d) => PathBuf::from(d),
        None => Path::new(path).parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from(".")),
    };
    let mut name = opener.about.name.clone();
    if opener.about.what == What::Folder && !name.to_ascii_lowercase().ends_with(".zip") {
        name.push_str(".zip");
    }
    let out_path = free_name(&folder, &name);
    // Written under another name first: nothing is left under the file's own name unless
    // every piece opened.
    let part = out_path.with_extension("theoslock-part");
    let mut out = File::create(&part).unwrap_or_else(|e| fail(&format!("{}: {}", part.display(), e)));
    let mut sealed = Vec::new();
    // (Thirty-two pieces at a go, which the cores share.)
    let mut k = 0;
    while k < pieces {
        let to = pieces.min(k + 32);
        let at = opener.place(k).0;
        let n = (opener.place(to).0.min(len) - at) as usize;
        sealed.resize(n, 0);
        let read = f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut sealed));
        let piece = read.map_err(|_| Why::Damaged).and_then(|()| opener.pieces_from(k, &sealed, to == pieces));
        k = to;
        match piece {
            Ok(p) => out.write_all(&p).unwrap_or_else(|e| {
                let _ = std::fs::remove_file(&part);
                fail(&format!("{}: {}", part.display(), e))
            }),
            Err(w) => {
                drop(out);
                let _ = std::fs::remove_file(&part);
                fail(why(w));
            }
        }
    }
    drop(out);
    std::fs::rename(&part, &out_path).unwrap_or_else(|e| fail(&format!("{}: {}", out_path.display(), e)));
    let what = match opener.about.what {
        What::File => "",
        What::Folder => " (a folder, packed as a ZIP)",
        What::FolderKey => " (a locked folder's key)",
    };
    println!("{}: {} bytes{}", out_path.display(), plain_len, what);
}

fn lock_file(o: &Options) {
    let Some(path) = o.files.first() else { fail("lock which file?") };
    let mut f = File::open(path).unwrap_or_else(|e| fail(&format!("{}: {}", path, e)));
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let out_path = match o.files.get(1) {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(format!("{}.locked", path)),
    };
    if out_path.exists() {
        fail(&format!("{} is already there", out_path.display()));
    }
    let secret = given(o, true);
    let how = How { cost: o.cost, ..How::default() };
    let label = if o.key_file.is_some() { "key" } else { "passphrase" };
    let (header, mut sealer) = lock::begin(&[(secret.secret(), label)], &how, &About::file(&name, 0), &mut random, &mut |_| true).unwrap_or_else(|| fail("there isn't the memory for the passphrase's work"));
    let mut out = File::create(&out_path).unwrap_or_else(|e| fail(&format!("{}: {}", out_path.display(), e)));
    let io = |r: std::io::Result<()>| r.unwrap_or_else(|e| fail(&format!("{}", e)));
    io(out.write_all(&header));
    // (Thirty-two pieces at a go, which the cores share.)
    let go = sealer.chunk() * 32;
    let mut piece = vec![0u8; go];
    let mut left = len;
    loop {
        let n = left.min(go as u64) as usize;
        io(f.read_exact(&mut piece[..n]));
        left -= n as u64;
        io(out.write_all(&sealer.pieces(&piece[..n], left == 0).unwrap()));
        if left == 0 {
            break;
        }
    }
    println!("{}: locked ({} bytes); the file it was made from is still there", out_path.display(), len);
}

fn about(o: &Options) {
    let Some(path) = o.files.first() else { fail("about which file?") };
    let (_, len, head) = head_of(path);
    let slots = lock::slots(&head).unwrap_or_else(|w| fail(why(w)));
    println!("{}: locked by Theos (XChaCha20-Poly1305, in pieces of {} KiB), {} bytes", path, (1u32 << head[12]) / 1024, len);
    for s in slots {
        match s.kind {
            Kind::Passphrase => println!("  opens with a passphrase (\"{}\")", s.label),
            Kind::Key => println!("  opens with a key (\"{}\")", s.label),
            Kind::Other(k) => println!("  opens another way this tool doesn't know (kind {})", k),
        }
    }
}

/// How quickly this computer locks and unlocks, in memory: 64 MiB in goes of thirty-two
/// pieces, on one core and on all of them.
fn speed() {
    let key = [7u8; 32];
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    for threads in [1, cores] {
        math::par::set_runner(spread, threads);
        let (header, mut sealer) = lock::begin(&[(Secret::Key(&key), "key")], &How::default(), &About::file("speed", 0), &mut random, &mut |_| true).unwrap();
        let opener = lock::open(&header, &Secret::Key(&key), &mut |_| true).unwrap_or_else(|w| fail(why(w)));
        let go = vec![0x5Au8; sealer.chunk() * 32];
        let t = std::time::Instant::now();
        let mut sealed = Vec::new();
        for _ in 0..32 {
            sealed = sealer.pieces(std::hint::black_box(&go), false).unwrap();
        }
        let locking = 64.0 / t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        for _ in 0..32 {
            assert!(opener.pieces_from(31 * 32, std::hint::black_box(&sealed), false).is_ok());
        }
        let unlocking = 64.0 / t.elapsed().as_secs_f64();
        println!("{} core{}: locking {:.0} MB/s, unlocking {:.0} MB/s", threads, if threads == 1 { "" } else { "s" }, locking, unlocking);
        if cores == 1 {
            break;
        }
    }
}

fn main() {
    math::par::set_runner(spread, std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = options(args.get(1..).unwrap_or(&[]));
    match args.first().map(String::as_str) {
        Some("unlock") => unlock(&o),
        Some("lock") => lock_file(&o),
        Some("about") => about(&o),
        Some("check") => std::process::exit(checks::run()),
        Some("speed") => speed(),
        _ => {
            eprintln!("theoslock unlock FILE.locked [FOLDER] | lock FILE [OUT] [--quick|--strong] | about FILE.locked | check | speed");
            eprintln!("  --key-file K: open or lock with 32 bytes kept in a file    --passphrase-file P: the passphrase from a file's first line");
            std::process::exit(2);
        }
    }
}
