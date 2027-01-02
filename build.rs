//! Build script: links the kernel with `linker.ld`, builds the separate apps (`apps/`) that
//! go inside it, makes its parts written in Bravo ready (`src/parts`), and stamps it with the commit it was built from and that commit's time
//! (shown on the crash screen and used to tell which of two Theos versions is newer when
//! updating from a USB drive).

use std::env;
use std::process::Command;

#[path = "tools/bravotest/src/historybase.rs"]
mod historybase;

/// A folder's files with this ending, in order.
fn files(folder: &str, ending: &str) -> Vec<std::path::PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == ending)).collect()).unwrap_or_default();
    all.sort();
    all
}

/// A file added to a list of them: a line with its name and how long it is, then its text.
fn list(all: &mut Vec<u8>, name: &str, path: &std::path::Path) {
    let text = std::fs::read(path).unwrap_or_default();
    all.extend_from_slice(format!("{} {}\n", name, text.len()).as_bytes());
    all.extend_from_slice(&text);
    all.push(b'\n');
}

fn main() {
    let dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    // PCs (x86-64) and 64-bit ARM computers (the Raspberry Pi) have a linker script each.
    let script = if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") { "linker-aarch64.ld" } else { "linker.ld" };
    println!("cargo:rustc-link-arg=-T{dir}/{script}");
    println!("cargo:rerun-if-changed={script}");
    let arm = env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64");
    // The kernel's parts written in Bravo (src/parts): made ready here, ahead of time, by
    // `bravoc` (tools/bravotest, built for this computer with the host tools' own stable
    // toolchain), for this kernel's processor: read, checked, instructions and machine
    // code. The kernel carries what it made (`parts.rs`) and has no compiler of its own. (Only the
    // files that are a part, which `part!` names there; the rest are files of functions those use.)
    let host = env::var("HOST").unwrap_or_default();
    let tools = format!("{dir}/tools/bravotest");
    let mut make = Command::new("cargo");
    make.current_dir(&tools).env_clear().args(["build", "--release", "--bin", "bravoc", "--target", &host]);
    for v in ["PATH", "HOME", "RUSTUP_HOME", "CARGO_HOME"] {
        if let Some(value) = env::var_os(v) {
            make.env(v, value);
        }
    }
    match make.status() {
        Ok(s) if s.success() => {}
        other => panic!("building bravoc (tools/bravotest) failed: {other:?}"),
    }
    let parts = format!("{dir}/target/parts/{}", if arm { "aarch64" } else { "x86_64" });
    let carried = std::fs::read_to_string(format!("{dir}/src/parts.rs")).unwrap_or_default();
    let mut sources: Vec<String> = carried.lines().filter_map(|l| l.strip_prefix("part!(")?.split('"').nth(1)).map(|name| format!("{dir}/src/parts/{name}.bravo")).collect();
    sources.push(format!("{dir}/src/pdf/pdf.bravo"));
    // (And the films' and songs': the kernel carries it, and so does each app that reads them.)
    sources.push(format!("{dir}/src/media/media.bravo"));
    // (And the PDF window's own, which only the docs program carries.)
    sources.push(format!("{dir}/apps/docs/src/pdfui.bravo"));
    // (And the history of these sources, which the Terminal asks: the docs program's as well.)
    sources.push(format!("{dir}/src/parts/history.bravo"));
    // What's built there is tried with before it's used: what each part is asked, and the
    // language's own tests, packed as one file.
    let mut checks = Vec::new();
    for (folder, from, ending) in [("questions", "src/parts/questions", "out"), ("run", "tools/bravotest/tests/run", "out"), ("step", "tools/bravotest/tests/step", "stepped"), ("reject", "tools/bravotest/tests/reject", "problems"), ("used", "tools/bravotest/tests/used", "")] {
        for path in files(&format!("{dir}/{from}"), "bravo") {
            for ending in ["bravo", "in", "steps", ending] {
                // (What it's told as it runs, if it asks or has a window, and how it's stepped
                // through: the `in` and the `steps` beside it.)
                let path = path.with_extension(ending);
                if !ending.is_empty() && (!["in", "steps"].contains(&ending) || path.exists()) {
                    list(&mut checks, &format!("{folder}/{}.{ending}", path.file_stem().unwrap_or_default().to_string_lossy()), &path);
                }
            }
        }
    }
    // (And what people do in the programs Theos ships, with what comes of it: `NAME.in` and
    // `NAME.out`, and `NAME.again.in` and `.out` if it has a second one.)
    for ending in ["in", "out"] {
        for path in files(&format!("{dir}/tools/bravotest/tests/apps"), ending) {
            list(&mut checks, &format!("apps/{}", path.file_name().unwrap_or_default().to_string_lossy()), &path);
        }
    }
    println!("cargo:rerun-if-changed=tools/bravotest/tests");
    std::fs::create_dir_all(&parts).expect("a folder for the parts");
    let checked = format!("{parts}/checks.txt");
    if std::fs::read(&checked).ok().as_ref() != Some(&checks) {
        std::fs::write(&checked, &checks).expect("writing what the parts are tried with");
    }
    // (And the kernel's memory, which stands alone: `src/memory.rs`. And the compiler itself, in
    // Bravo, packed: what's built where Theos runs is made by it. And the programs Theos ships,
    // the calculator and on, packed with their machine code: the files of `apps/bravo` that are
    // an app and not something apps use.)
    let shipped: Vec<String> = files(&format!("{dir}/apps/bravo"), "bravo").iter().filter(|p| std::fs::read_to_string(p).is_ok_and(|t| t.lines().any(|l| l.starts_with("app ")))).map(|p| p.file_stem().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let made = Command::new(format!("{tools}/target/{host}/release/bravoc")).arg(if arm { "aarch64" } else { "x86_64" }).arg(&parts).args(&sources).arg("--alone").arg(format!("{dir}/src/parts/heap.bravo")).arg("--packed").arg(format!("{dir}/src/parts/compiler.bravo")).arg("--pack").arg(&checked).args(["--pack", &format!("{parts}/pdf.bravo-made"), "--pack", &format!("{parts}/pdfui.bravo-made"), "--pack", &format!("{parts}/history.bravo-made")]).args(shipped.iter().flat_map(|name| [String::from("--packed"), format!("{dir}/apps/bravo/{name}.bravo")])).status();
    match made {
        Ok(s) if s.success() => {}
        other => panic!("making the kernel's parts in Bravo ready (src/parts) failed: {other:?}"),
    }
    // Their sources, for building them where Theos runs (`src/own.rs`): each a line with its
    // name and how long it is, then its text.
    let mut all = Vec::new();
    // (With each one's way from here, for what's said of the state they're in.)
    let mut ways = Vec::new();
    let mut way = |path: &std::path::Path| {
        ways.push((path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), path.strip_prefix(&dir).unwrap_or(path).to_string_lossy().into_owned()));
    };
    for path in files(&format!("{dir}/src/parts"), "bravo") {
        list(&mut all, &path.file_stem().unwrap_or_default().to_string_lossy(), &path);
        way(&path);
    }
    // (The PDF reader's and the films' and songs' too, and the PDF window's, which apps carry,
    // and the programs Theos ships: in one folder there, so no two files have the same name.)
    for folder in ["src/pdf", "src/media", "apps/bravo"] {
        for path in files(&format!("{dir}/{folder}"), "bravo") {
            list(&mut all, &path.file_stem().unwrap_or_default().to_string_lossy(), &path);
            way(&path);
        }
    }
    let window = std::path::PathBuf::from(format!("{dir}/apps/docs/src/pdfui.bravo"));
    list(&mut all, "pdfui", &window);
    way(&window);
    // (Nothing, where git can't say: the history says then that there's nothing to go on from.)
    let base = historybase::base(std::path::Path::new(&dir), &ways).unwrap_or_default();
    let stood = format!("{parts}/base.txt");
    if std::fs::read_to_string(&stood).ok().as_ref() != Some(&base) {
        std::fs::write(&stood, &base).expect("writing the state of the sources");
    }
    let listed = format!("{parts}/sources.txt");
    if std::fs::read(&listed).ok().as_ref() != Some(&all) {
        std::fs::write(&listed, &all).expect("writing the parts' sources");
    }
    println!("cargo:rustc-env=THEOS_PARTS={parts}");
    println!("cargo:rerun-if-changed=tools/bravotest/src");
    // The separate apps (apps/): programs of their own for the same kind of computer,
    // built here and kept inside the kernel's file (`user.rs` starts them). Their own build
    // directory, and none of this build's settings handed down.
    let (target, built) = if arm { (String::from("aarch64-unknown-none"), "aarch64-unknown-none") } else { (format!("{dir}/apps/x86_64-theos-app.json"), "x86_64-theos-app") };
    let out = format!("{dir}/target/apps");
    let mut cargo = Command::new(env::var("CARGO").unwrap_or_else(|_| String::from("cargo")));
    cargo.current_dir(format!("{dir}/apps")).args(["build", "--release", "--target", &target, "--target-dir", &out]);
    // (The docs program carries one in Bravo made ready too, its PDF reader's, and the apps'
    // library the films' and songs'.)
    cargo.env("THEOS_PARTS", &parts);
    for v in ["CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET", "CARGO_BUILD_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"] {
        cargo.env_remove(v);
    }
    match cargo.status() {
        Ok(s) if s.success() => {}
        other => panic!("building the separate apps (apps/) failed: {other:?}"),
    }
    println!("cargo:rustc-env=THEOS_APPS={out}/{built}/release");
    println!("cargo:rerun-if-changed=apps");
    // Which commit this kernel was built from (shown on the crash screen, so a photo of it
    // can be matched to the right kernel to look up addresses with `mkimg sym`).
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| String::from("unknown"));
    let dirty = Command::new("git").args(["status", "--porcelain", "--untracked-files=no"]).output().map(|o| !o.stdout.is_empty()).unwrap_or(false);
    println!("cargo:rustc-env=THEOS_BUILD={}{}", commit, if dirty { "+" } else { "" });
    let time = Command::new("git").args(["log", "-1", "--format=%ct"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| String::from("0"));
    println!("cargo:rustc-env=THEOS_BUILD_TIME={}", time);
    // Theos's version (VERSION: the last checkpoint's, or the one being made) and the build's
    // number (how many commits there are up to this one), shown in Settings > About, the log
    // and the crash screen: "0.9, build 1342".
    let version = std::fs::read_to_string("VERSION").map(|v| v.trim().to_string()).unwrap_or_default();
    let version = if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') { String::from("0") } else { version };
    println!("cargo:rustc-env=THEOS_VERSION={}", version);
    let number = Command::new("git").args(["rev-list", "--count", "HEAD"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| s.parse::<u32>().is_ok()).unwrap_or_else(|| String::from("0"));
    println!("cargo:rustc-env=THEOS_BUILD_NUMBER={}", number);
    println!("cargo:rerun-if-changed=VERSION");
    // A new commit moves HEAD or the branch it's on. (Not .git/index: `git status` rewrites it
    // just to refresh its timestamps, which made every build after one start from scratch.)
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads");
    println!("cargo:rerun-if-changed=.git/packed-refs");
    println!("cargo:rerun-if-changed=src");
    // (`theos_app` is set when kernel files are built into an app that runs separately;
    // `theos_kernel` here, which leaves Bravo's compiler in Rust out of `src/bravo`.)
    println!("cargo::rustc-check-cfg=cfg(theos_app)");
    println!("cargo::rustc-check-cfg=cfg(theos_kernel)");
    println!("cargo:rustc-cfg=theos_kernel");
}
