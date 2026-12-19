//! vaulttest: Theos's vault (src/vault.rs) checked on another computer, with the same code
//! Theos runs, over a folder of real files standing in for Theos storage.
//!
//!     vaulttest check            every check below, in a folder of its own under /tmp
//!     vaulttest put FOLDER...    FOLDERs (paths under the current folder) copied to a
//!                                scratch folder and put in a vault there; what they came
//!                                to and how long it took (nothing of yours is changed)
//!
//! The checks: files of every kind put in and taken out byte for byte (empty, one byte, a
//! piece exactly, many pieces, text, noise, folders with nothing in them); a file put in
//! twice kept once; a long file with bytes put at its front kept almost all once; text
//! packed smaller and noise not tried twice; deleting and tidying giving the disk back;
//! locking (the names and the pieces' ids hidden, the right passphrase opens it, a wrong
//! one doesn't, everything still comes out) and taking the lock off; a byte changed in a
//! pack found, with the file left in the vault; and a job that can't write part way
//! leaving the vault as it was and the files where they were.
//!
//! Build: cargo build --release --target <this computer>

extern crate alloc;

#[path = "../../../src/math/mod.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../../src/lock.rs"]
#[allow(dead_code)]
mod lock;
#[path = "../../../src/flate.rs"]
#[allow(dead_code)]
mod flate;
#[path = "../../../src/vault.rs"]
#[allow(dead_code)]
mod vault;

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use vault::{Hands, Job, Source, Task, Vault, Why};

/// A folder standing in for Theos storage, its "Vault" folder the vault's.
struct Disk {
    top: PathBuf,
    writing: Option<(PathBuf, File)>,
    /// Writes of the vault's own files that may happen before one fails (for the check of
    /// a job that can't finish).
    writes_left: Option<usize>,
}

impl Disk {
    fn new(top: &Path) -> Disk {
        fs::create_dir_all(top.join(vault::FOLDER)).unwrap();
        Disk { top: top.to_path_buf(), writing: None, writes_left: None }
    }
    fn shelf_path(&self, name: &str) -> PathBuf {
        self.top.join(vault::FOLDER).join(name)
    }
}

fn err(e: std::io::Error) -> String {
    e.to_string()
}

impl Hands for Disk {
    fn shelf(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        match fs::read(self.shelf_path(name)) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(err(e)),
        }
    }
    fn shelf_part(&mut self, name: &str, at: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut f = File::open(self.shelf_path(name)).map_err(err)?;
        f.seek(SeekFrom::Start(at)).map_err(err)?;
        let mut out = Vec::with_capacity(len);
        f.take(len as u64).read_to_end(&mut out).map_err(err)?;
        Ok(out)
    }
    fn shelve(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        if let Some(n) = self.writes_left.as_mut() {
            if *n == 0 {
                return Err(String::from("the disk is full (as the check has it)"));
            }
            *n -= 1;
        }
        let new = self.shelf_path(&format!("{}.new", name));
        fs::write(&new, data).map_err(err)?;
        fs::rename(&new, self.shelf_path(name)).map_err(err)
    }
    fn unshelve(&mut self, name: &str) -> Result<(), String> {
        fs::remove_file(self.shelf_path(name)).map_err(err)
    }
    fn shelf_names(&mut self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for e in fs::read_dir(self.top.join(vault::FOLDER)).map_err(err)? {
            out.push(e.map_err(err)?.file_name().to_string_lossy().into_owned());
        }
        Ok(out)
    }
    fn part(&mut self, path: &str, at: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut f = File::open(self.top.join(path)).map_err(err)?;
        f.seek(SeekFrom::Start(at)).map_err(err)?;
        let mut out = Vec::with_capacity(len);
        f.take(len as u64).read_to_end(&mut out).map_err(err)?;
        Ok(out)
    }
    fn begin(&mut self, path: &str, _len: u64, _time: u32) -> Result<String, String> {
        let (dir, name) = vault::split(path);
        fs::create_dir_all(self.top.join(dir)).map_err(err)?;
        let mut chosen = String::from(path);
        let (stem, ext) = match name.rfind('.') {
            Some(k) if k > 0 => (&name[..k], &name[k..]),
            _ => (name, ""),
        };
        let mut k = 2;
        while self.top.join(&chosen).exists() {
            chosen = if dir.is_empty() { format!("{} ({}){}", stem, k, ext) } else { format!("{}/{} ({}){}", dir, stem, k, ext) };
            k += 1;
        }
        let full = self.top.join(&chosen);
        let f = File::create(&full).map_err(err)?;
        self.writing = Some((full, f));
        Ok(chosen)
    }
    fn push(&mut self, data: &[u8]) -> Result<(), String> {
        self.writing.as_mut().ok_or("nothing begun")?.1.write_all(data).map_err(err)
    }
    fn end(&mut self) -> Result<(), String> {
        self.writing.take().ok_or("nothing begun")?;
        Ok(())
    }
    fn abandon(&mut self) {
        if let Some((p, f)) = self.writing.take() {
            drop(f);
            let _ = fs::remove_file(p);
        }
    }
    fn folder(&mut self, path: &str) -> Result<(), String> {
        fs::create_dir_all(self.top.join(path)).map_err(err)
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        let p = self.top.join(path);
        if p.is_dir() {
            fs::remove_dir_all(p).map_err(err)
        } else {
            fs::remove_file(p).map_err(err)
        }
    }
    fn random(&mut self, out: &mut [u8]) {
        File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).unwrap();
    }
    fn room(&mut self, _bytes: usize) -> bool {
        true
    }
}

/// What a choice of things (paths from the top) comes to: every file under them, with its
/// size, and every folder.
fn gather(top: &Path, chosen: &[&str]) -> (Vec<Source>, Vec<String>) {
    fn walk(top: &Path, rel: &str, files: &mut Vec<Source>, folders: &mut Vec<String>) {
        let p = top.join(rel);
        if p.is_dir() {
            folders.push(String::from(rel));
            let mut names: Vec<String> = fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            for n in names {
                walk(top, &format!("{}/{}", rel, n), files, folders);
            }
        } else {
            files.push(Source { path: String::from(rel), size: fs::metadata(&p).unwrap().len(), time: 0 });
        }
    }
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    for c in chosen {
        walk(top, c, &mut files, &mut folders);
    }
    (files, folders)
}

fn run(v: &mut Vault, disk: &mut Disk, task: Task) -> Result<String, String> {
    let mut job = Job::new(task);
    let mut steps = 0;
    while !job.finished() {
        job.step(v, disk);
        steps += 1;
        assert!(steps < 1_000_000, "a job that never ends");
    }
    job.outcome.unwrap()
}

fn put(v: &mut Vault, disk: &mut Disk, chosen: &[&str]) -> Result<String, String> {
    let (files, folders) = gather(&disk.top, chosen);
    let tops = chosen.iter().map(|s| String::from(*s)).collect();
    run(v, disk, Task::Put { files, folders, tops })
}

fn take_out(v: &mut Vault, disk: &mut Disk, chosen: &[&str]) -> Result<String, String> {
    run(v, disk, Task::TakeOut { paths: chosen.iter().map(|s| String::from(*s)).collect() })
}

/// The vault's size on the disk: its packs (the catalog and key apart).
fn packs_size(disk: &Disk) -> u64 {
    fs::read_dir(disk.top.join(vault::FOLDER)).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name().to_string_lossy().starts_with("pack-")).map(|e| e.metadata().unwrap().len()).sum()
}

/// Bytes from a simple generator (the same each time for a seed).
fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 32) as u8
        })
        .collect()
}

/// Text that packs about as written words do: words from a list, chosen by the generator.
fn text(n: usize, seed: u64) -> Vec<u8> {
    let words = ["the", "vault", "keeps", "each", "piece", "once", "and", "packs", "what", "it", "can", "Theos", "storage", "a", "file", "of", "photos", "letters", "from", "home", "summer", "garden", "river", "bread", "music", "evening"];
    let r = noise(n, seed);
    let mut out = Vec::with_capacity(n + 16);
    let mut k = 0;
    while out.len() < n {
        let w = words[(r[k % r.len()] as usize) % words.len()];
        out.extend_from_slice(w.as_bytes());
        out.push(if r[(k + 1) % r.len()] % 13 == 0 { b'\n' } else { b' ' });
        k += 2;
    }
    out.truncate(n);
    out
}

fn fresh(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("vaulttest-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(top: &Path, rel: &str, data: &[u8]) {
    let p = top.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

struct Checks {
    passed: usize,
    failed: usize,
}

impl Checks {
    fn that(&mut self, ok: bool, what: &str) {
        if ok {
            self.passed += 1;
        } else {
            self.failed += 1;
            println!("FAILED: {}", what);
        }
    }
}

fn check() {
    let mut c = Checks { passed: 0, failed: 0 };
    let t0 = Instant::now();

    // ---- every kind of file, out byte for byte -------------------------------------------
    {
        let top = fresh("kinds");
        let mut disk = Disk::new(&top);
        let piece = 16 << 10;
        let files: Vec<(&str, Vec<u8>)> = vec![
            ("Letters/empty.txt", Vec::new()),
            ("Letters/one.txt", vec![b'x']),
            ("Letters/piece.bin", noise(piece, 1)),
            ("Letters/notes.txt", text(300_000, 2)),
            ("Photos/noise.jpg", noise(1_500_000, 3)),
            ("Photos/Trip/long.txt", text(5_000_000, 4)),
            ("top.txt", text(70_000, 5)),
        ];
        for (p, d) in &files {
            write(&top, p, d);
        }
        fs::create_dir_all(top.join("Letters/Nothing here")).unwrap();
        let mut v = Vault::open(&mut disk, None).unwrap();
        let said = put(&mut v, &mut disk, &["Letters", "Photos", "top.txt"]);
        c.that(said.is_ok(), &format!("files put in: {:?}", said));
        c.that(!top.join("Letters").exists() && !top.join("Photos").exists() && !top.join("top.txt").exists(), "what was put in is taken from where it was");
        let names: Vec<String> = v.list("").iter().map(|s| s.name.clone()).collect();
        c.that(names == ["Letters", "Photos", "top.txt"], &format!("the vault's top: {:?}", names));
        let inner: Vec<String> = v.list("Letters").iter().map(|s| s.name.clone()).collect();
        c.that(inner == ["Nothing here", "empty.txt", "notes.txt", "one.txt", "piece.bin"], &format!("a folder in the vault: {:?}", inner));
        let packs = packs_size(&disk);
        let raw: u64 = files.iter().map(|(_, d)| d.len() as u64).sum();
        println!("kinds: {} bytes kept in {} ({}%); {}", raw, packs, packs * 100 / raw.max(1), vault::sizes_said(&v));
        c.that(packs < raw * 2 / 3, "text packs smaller");
        // Opened again from the disk: the same.
        let mut v2 = Vault::open(&mut disk, None).unwrap();
        c.that(v2.items.len() == files.len() && v2.folders.len() == v.folders.len(), "the catalog read back");
        let said = take_out(&mut v2, &mut disk, &["Letters", "Photos", "top.txt"]);
        c.that(said.is_ok(), &format!("taken out: {:?}", said));
        for (p, d) in &files {
            let back = fs::read(top.join(p)).unwrap_or_default();
            c.that(&back == d, &format!("{} came back the same", p));
        }
        c.that(top.join("Letters/Nothing here").is_dir(), "an empty folder came back");
        c.that(v2.items.is_empty() && v2.folders.is_empty(), "nothing left in the vault");
        // Only the photo of noise wasn't packed; it was tried once.
        let _ = fs::remove_dir_all(&top);
    }

    // ---- kept once ----------------------------------------------------------------------
    {
        let top = fresh("once");
        let mut disk = Disk::new(&top);
        let a = text(3_000_000, 10);
        write(&top, "a.txt", &a);
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["a.txt"]).unwrap();
        let first = packs_size(&disk);
        // The same again, and under another name.
        write(&top, "a.txt", &a);
        write(&top, "copy of a.txt", &a);
        put(&mut v, &mut disk, &["a.txt", "copy of a.txt"]).unwrap();
        let second = packs_size(&disk);
        c.that(second == first, &format!("the same file put in twice more takes nothing more ({} then {})", first, second));
        let names: Vec<String> = v.list("").iter().map(|s| s.name.clone()).collect();
        c.that(names == ["a (2).txt", "a.txt", "copy of a.txt"], &format!("a name taken in the vault gets another: {:?}", names));
        // Noise with 100 bytes put in front, and a few bytes changed in the middle.
        let b = noise(8_000_000, 11);
        write(&top, "b.bin", &b);
        put(&mut v, &mut disk, &["b.bin"]).unwrap();
        let before = packs_size(&disk);
        let mut b2 = noise(100, 12);
        b2.extend_from_slice(&b);
        b2[4_000_000] ^= 0xff;
        write(&top, "b2.bin", &b2);
        put(&mut v, &mut disk, &["b2.bin"]).unwrap();
        let added = packs_size(&disk) - before;
        println!("once: 8 MB of noise with 100 bytes put in front and one changed: {} bytes more kept", added);
        c.that(added < 600_000, "a file with bytes put in front is kept almost all once");
        let said = take_out(&mut v, &mut disk, &["b2.bin", "a (2).txt"]);
        c.that(said.is_ok() && fs::read(top.join("b2.bin")).unwrap() == b2 && fs::read(top.join("a (2).txt")).unwrap() == a, "the shared pieces come out right");
        let _ = fs::remove_dir_all(&top);
    }

    // ---- deleting and tidying -------------------------------------------------------------
    {
        let top = fresh("tidy");
        let mut disk = Disk::new(&top);
        for k in 0..6 {
            write(&top, &format!("f{}.bin", k), &noise(3_000_000, 20 + k));
        }
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["f0.bin", "f1.bin", "f2.bin", "f3.bin", "f4.bin", "f5.bin"]).unwrap();
        let full = packs_size(&disk);
        let said = run(&mut v, &mut disk, Task::Delete { paths: vec![String::from("f0.bin"), String::from("f1.bin"), String::from("f2.bin"), String::from("f3.bin")] });
        let after = packs_size(&disk);
        println!("tidy: 18 MB of noise kept in {}; 12 MB deleted, then {} ({:?})", full, after, said);
        c.that(said.is_ok() && after < full * 45 / 100, "deleting gives the disk back");
        let v2 = Vault::open(&mut disk, None).unwrap();
        c.that(v2.items.len() == 2, "what's left is in the catalog");
        let mut v2 = v2;
        take_out(&mut v2, &mut disk, &["f4.bin", "f5.bin"]).unwrap();
        c.that(fs::read(top.join("f4.bin")).unwrap() == noise(3_000_000, 24) && fs::read(top.join("f5.bin")).unwrap() == noise(3_000_000, 25), "what was left comes out right after tidying");
        let _ = fs::remove_dir_all(&top);
    }

    // ---- locking ------------------------------------------------------------------------
    {
        let top = fresh("lock");
        let mut disk = Disk::new(&top);
        let letter = text(400_000, 30);
        let photo = noise(700_000, 31);
        write(&top, "Secret letters/To Ann.txt", &letter);
        write(&top, "Secret letters/photo.jpg", &photo);
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["Secret letters"]).unwrap();
        let t = Instant::now();
        let said = run(&mut v, &mut disk, Task::Lock { words: String::from("correct horse battery"), cost: lock::QUICK });
        println!("lock: {:?} in {} ms", said, t.elapsed().as_millis());
        c.that(said.is_ok() && v.locked(), "locked");
        let catalog = fs::read(top.join("Vault/Catalog")).unwrap();
        let shows = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
        c.that(!shows(&catalog, b"Secret letters") && !shows(&catalog, b"To Ann"), "a locked vault's names are hidden");
        let mut all_packs = Vec::new();
        for e in fs::read_dir(top.join("Vault")).unwrap() {
            let e = e.unwrap();
            if e.file_name().to_string_lossy().starts_with("pack-") {
                all_packs.extend(fs::read(e.path()).unwrap());
            }
        }
        c.that(!shows(&all_packs, &photo[1000..1032]), "a locked vault's pieces are hidden");
        c.that(Vault::look(&mut disk) == Ok(Some(true)), "a locked vault is seen to be locked before it's opened");
        c.that(matches!(Vault::open(&mut disk, None), Err(Why::Locked)), "a locked vault doesn't open without its passphrase");
        c.that(matches!(Vault::open(&mut disk, Some("wrong horse")), Err(Why::WrongPassphrase)), "nor with a wrong one");
        let mut v = Vault::open(&mut disk, Some("correct horse battery")).unwrap();
        c.that(v.items.len() == 2 && v.locked(), "the right one opens it");
        // Put in while locked, kept once while locked, then out.
        write(&top, "again.txt", &letter);
        let before = packs_size(&disk);
        put(&mut v, &mut disk, &["again.txt"]).unwrap();
        c.that(packs_size(&disk) == before, "a locked vault keeps the same pieces once too");
        take_out(&mut v, &mut disk, &["Secret letters"]).unwrap();
        c.that(fs::read(top.join("Secret letters/To Ann.txt")).unwrap() == letter && fs::read(top.join("Secret letters/photo.jpg")).unwrap() == photo, "what's in a locked vault comes out right");
        let said = run(&mut v, &mut disk, Task::Unlock);
        c.that(said.is_ok() && !v.locked() && !top.join("Vault/Key.locked").exists(), &format!("the lock taken off: {:?}", said));
        let mut v = Vault::open(&mut disk, None).unwrap();
        take_out(&mut v, &mut disk, &["again.txt"]).unwrap();
        c.that(fs::read(top.join("again.txt")).unwrap() == letter, "and what's in it still comes out");
        let _ = fs::remove_dir_all(&top);
    }

    // ---- damage found -------------------------------------------------------------------
    for locked in [false, true] {
        let top = fresh("damage");
        let mut disk = Disk::new(&top);
        let data = text(500_000, 40);
        write(&top, "d.txt", &data);
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["d.txt"]).unwrap();
        if locked {
            run(&mut v, &mut disk, Task::Lock { words: String::from("pass"), cost: lock::QUICK }).unwrap();
        }
        let pack = fs::read_dir(top.join("Vault")).unwrap().map(|e| e.unwrap().path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("pack-")).unwrap();
        let mut b = fs::read(&pack).unwrap();
        let k = b.len() / 2;
        b[k] ^= 1;
        fs::write(&pack, &b).unwrap();
        let mut v = Vault::open(&mut disk, if locked { Some("pass") } else { None }).unwrap();
        let said = take_out(&mut v, &mut disk, &["d.txt"]);
        c.that(said.is_err() && !top.join("d.txt").exists() && v.items.len() == 1, &format!("a changed byte in a {} vault is found and the file left in it: {:?}", if locked { "locked" } else { "plain" }, said));
        let _ = fs::remove_dir_all(&top);
    }

    // ---- a job that can't finish --------------------------------------------------------
    {
        let top = fresh("stopped");
        let mut disk = Disk::new(&top);
        write(&top, "kept.txt", &text(100_000, 50));
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["kept.txt"]).unwrap();
        let catalog = fs::read(top.join("Vault/Catalog")).unwrap();
        let big = noise(40_000_000, 51);
        write(&top, "big.bin", &big);
        // One pack written, then the disk "full".
        disk.writes_left = Some(1);
        let said = put(&mut v, &mut disk, &["big.bin"]);
        disk.writes_left = None;
        c.that(said.is_err(), "a job that can't write says so");
        c.that(fs::read(top.join("big.bin")).map(|b| b == big).unwrap_or(false), "and the file is where it was");
        c.that(fs::read(top.join("Vault/Catalog")).unwrap() == catalog, "and the catalog is as it was");
        let names: Vec<String> = fs::read_dir(top.join("Vault")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        c.that(names.iter().filter(|n| n.starts_with("pack-")).count() == 1, &format!("and the pack it wrote is gone: {:?}", names));
        c.that(v.items.len() == 1, "and what's open is what's on the disk");
        let said = put(&mut v, &mut disk, &["big.bin"]);
        c.that(said.is_ok(), "then it can be done again");
        take_out(&mut v, &mut disk, &["big.bin"]).unwrap();
        c.that(fs::read(top.join("big.bin")).unwrap() == big, "and comes out right");
        let _ = fs::remove_dir_all(&top);
    }

    // ---- taken out beside one of the same name; what's taken out given back ------------
    {
        let top = fresh("out");
        let mut disk = Disk::new(&top);
        for k in 0..4 {
            write(&top, &format!("Music/s{}.mp3", k), &noise(2_500_000, 70 + k));
        }
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["Music"]).unwrap();
        let full = packs_size(&disk);
        write(&top, "Music/s0.mp3", b"another song of the same name");
        let said = take_out(&mut v, &mut disk, &["Music/s0.mp3", "Music/s1.mp3", "Music/s2.mp3"]);
        c.that(said.is_ok() && fs::read(top.join("Music/s0 (2).mp3")).map(|b| b == noise(2_500_000, 70)).unwrap_or(false) && fs::read(top.join("Music/s0.mp3")).unwrap() == b"another song of the same name", &format!("taken out beside one of the same name, under another: {:?}", said));
        let after = packs_size(&disk);
        println!("out: 10 MB of songs kept in {}; 7.5 MB taken out, then {}", full, after);
        c.that(after < full / 2, "what's taken out gives the disk back");
        let names: Vec<String> = v.list("Music").iter().map(|s| s.name.clone()).collect();
        c.that(names == ["s3.mp3"], &format!("what's left: {:?}", names));
        let _ = fs::remove_dir_all(&top);
    }

    // ---- many small files -----------------------------------------------------------------
    {
        let top = fresh("small");
        let mut disk = Disk::new(&top);
        for k in 0..2000 {
            // (Half of them the same as another.)
            write(&top, &format!("Notes/{:02}/note {}.txt", k % 40, k), &text(1000 + (k % 1000) * 7, (k % 1000) as u64));
        }
        let mut v = Vault::open(&mut disk, None).unwrap();
        let t = Instant::now();
        put(&mut v, &mut disk, &["Notes"]).unwrap();
        let put_ms = t.elapsed().as_millis();
        let (files, raw, kept) = v.sizes();
        let catalog = fs::metadata(top.join("Vault/Catalog")).unwrap().len();
        println!("small: {} notes, {} bytes kept in {} (catalog {} bytes), put in {} ms", files, raw, kept, catalog, put_ms);
        c.that(files == 2000 && v.pieces.len() == 1000 && kept * 4 < raw, "two thousand notes, half of them the same, kept once and packed");
        let t = Instant::now();
        take_out(&mut v, &mut disk, &["Notes"]).unwrap();
        println!("small: taken out in {} ms", t.elapsed().as_millis());
        c.that((0..2000).all(|k| fs::read(top.join(format!("Notes/{:02}/note {}.txt", k % 40, k))).map(|b| b == text(1000 + (k % 1000) * 7, (k % 1000) as u64)).unwrap_or(false)), "and every one came out the same");
        let _ = fs::remove_dir_all(&top);
    }

    // ---- locking that can't finish; tidying a locked vault ---------------------------------
    {
        let top = fresh("lockstop");
        let mut disk = Disk::new(&top);
        let a = noise(20_000_000, 80);
        write(&top, "a.bin", &a);
        let mut v = Vault::open(&mut disk, None).unwrap();
        put(&mut v, &mut disk, &["a.bin"]).unwrap();
        disk.writes_left = Some(2);
        let said = run(&mut v, &mut disk, Task::Lock { words: String::from("pass"), cost: lock::QUICK });
        disk.writes_left = None;
        c.that(said.is_err() && !v.locked(), &format!("locking that can't write says so: {:?}", said));
        let mut v = Vault::open(&mut disk, None).unwrap();
        c.that(v.items.len() == 1 && !v.locked(), "and the vault opens as it was, without a passphrase");
        run(&mut v, &mut disk, Task::Lock { words: String::from("pass"), cost: lock::QUICK }).unwrap();
        write(&top, "b.bin", &noise(20_000_000, 81));
        let mut v = Vault::open(&mut disk, Some("pass")).unwrap();
        put(&mut v, &mut disk, &["b.bin"]).unwrap();
        let before = packs_size(&disk);
        run(&mut v, &mut disk, Task::Delete { paths: vec![String::from("a.bin")] }).unwrap();
        let after = packs_size(&disk);
        c.that(after < before * 6 / 10 && v.locked(), &format!("a locked vault is tidied ({} then {})", before, after));
        let mut v = Vault::open(&mut disk, Some("pass")).unwrap();
        take_out(&mut v, &mut disk, &["b.bin"]).unwrap();
        c.that(fs::read(top.join("b.bin")).unwrap() == noise(20_000_000, 81), "and what's left comes out right");
        let leftovers: Vec<String> = fs::read_dir(top.join("Vault")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("pack-")).collect();
        c.that(leftovers.is_empty(), &format!("an empty vault keeps no packs: {:?}", leftovers));
        let _ = fs::remove_dir_all(&top);
    }

    // ---- where pieces are cut -------------------------------------------------------------
    {
        let data = noise(20_000_000, 60);
        let mut at = 0;
        let mut sizes = Vec::new();
        while at < data.len() {
            let k = vault::cut(&data[at..]);
            sizes.push(k);
            at += k;
        }
        let average = data.len() / sizes.len();
        let least = sizes[..sizes.len() - 1].iter().min().unwrap();
        let most = sizes.iter().max().unwrap();
        println!("cut: 20 MB of noise in {} pieces, {} bytes on average ({} to {})", sizes.len(), average, least, most);
        c.that(*least >= 16 << 10 && *most <= 256 << 10 && average > 40_000 && average < 90_000, "pieces are of the sizes they should be");
    }

    println!("{} checks passed, {} failed ({} ms)", c.passed, c.failed, t0.elapsed().as_millis());
    if c.failed > 0 {
        std::process::exit(1);
    }
}

/// Real folders put in a vault in a scratch copy: what they come to, and how fast.
fn measure(folders: &[String]) {
    let top = fresh("measure");
    let mut chosen = Vec::new();
    for f in folders {
        let name = Path::new(f).file_name().unwrap().to_string_lossy().into_owned();
        let status = std::process::Command::new("cp").arg("-r").arg(f).arg(top.join(&name)).status().unwrap();
        assert!(status.success());
        chosen.push(name);
    }
    let mut disk = Disk::new(&top);
    let mut v = Vault::open(&mut disk, None).unwrap();
    let chosen_refs: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    let (files, _) = gather(&top, &chosen_refs);
    let raw: u64 = files.iter().map(|f| f.size).sum();
    let t = Instant::now();
    put(&mut v, &mut disk, &chosen_refs).unwrap();
    let put_ms = t.elapsed().as_millis().max(1);
    let t = Instant::now();
    take_out(&mut v, &mut disk, &chosen_refs).unwrap();
    let out_ms = t.elapsed().as_millis().max(1);
    let mut v = Vault::open(&mut disk, None).unwrap();
    put(&mut v, &mut disk, &chosen_refs).unwrap();
    println!("{} files, {}; kept in {} on the disk; {}", files.len(), vault::human(raw), vault::human(packs_size(&disk)), vault::sizes_said(&v));
    println!("put in (read back and checked too): {} ms, {:.1} MB/s; taken out: {} ms, {:.1} MB/s", put_ms, raw as f64 / 1e3 / put_ms as f64, out_ms, raw as f64 / 1e3 / out_ms as f64);
    let _ = fs::remove_dir_all(&top);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("check") => check(),
        Some("put") if args.len() > 1 => measure(&args[1..]),
        _ => {
            eprintln!("vaulttest check | vaulttest put FOLDER...");
            std::process::exit(2);
        }
    }
}
