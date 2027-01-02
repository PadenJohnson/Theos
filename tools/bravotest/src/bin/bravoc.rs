//! Bravo made ready ahead of time, for the kernel's parts written in Bravo (`src/parts`):
//! each program read, checked, turned into instructions, and given machine code for the
//! processor named, then written as the bytes Theos reads a program made ready back from
//! (`src/bravo/image.rs`), with its machine code beside them in a file of its own, which
//! the kernel carries among its code (`src/parts.rs`). The kernel's build script runs it
//! (`build.rs`), for the kernel it's building; the kernel has no compiler of its own.
//!
//!   bravoc aarch64|x86_64 OUT_DIR FILE.bravo... [--packed FILE.bravo] [--pack FILE]
//!
//! For each FILE, NAME.bravo-made (the program, saying only how long its machine code is and
//! a sum of its bytes) and NAME.code (the machine code; empty if it has none) in OUT_DIR,
//! written only when they've changed. (`--packed FILE` besides: NAME.packed, one file with the
//! program and its machine code in it, packed by Theos's own `flate`; for a program that's
//! read back only now and then, as the compiler is. `--pack FILE`: any file, as NAME.packed.
//! `--alone FILE`: a part of Theos that stands alone (`src/alone.rs`), NAME.rs besides, what the
//! kernel has to know to go into it.) The machine code is made for values laid out as they
//! are here; a kernel whose values aren't laid out the same runs the part without it (the
//! bytes say which layout it was made for).

use std::path::Path;

use bravotest::{bravo, flate};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(processor), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("bravoc: bravoc aarch64|x86_64 OUT_DIR FILE.bravo...");
        std::process::exit(2);
    };
    if processor != "aarch64" && processor != "x86_64" {
        eprintln!("bravoc: machine code is made for aarch64 or x86_64, not {}", processor);
        std::process::exit(2);
    }
    let Some(lay) = bravo::native::layout() else {
        eprintln!("bravoc: values here aren't laid out as machine code takes them");
        std::process::exit(1);
    };
    let out = Path::new(out);
    if let Err(e) = std::fs::create_dir_all(out) {
        eprintln!("bravoc: {}: {}", out.display(), e);
        std::process::exit(1);
    }
    let mut bad = false;
    for (k, file) in args.iter().enumerate().skip(2).filter(|(_, a)| !matches!(a.as_str(), "--packed" | "--pack" | "--alone")) {
        if args[k - 1] == "--pack" {
            // (Packed again only when it isn't what was packed the last time, which is kept.)
            let Ok(bytes) = std::fs::read(file) else {
                eprintln!("bravoc: can't read {}", file);
                bad = true;
                continue;
            };
            let name = Path::new(file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let (was, packed) = (out.join(format!("{}.was", name)), out.join(format!("{}.packed", name)));
            if !packed.exists() || std::fs::read(&was).ok().as_ref() != Some(&bytes) {
                let small = flate::deflate(&bytes);
                println!("bravoc: {}: {} bytes packed into {}", name, bytes.len(), small.len());
                if let Err(e) = std::fs::write(&packed, &small).and_then(|_| std::fs::write(&was, &bytes)) {
                    eprintln!("bravoc: {}: {}", packed.display(), e);
                    bad = true;
                }
            }
            continue;
        }
        let packed = args[k - 1] == "--packed";
        let path = Path::new(file);
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let Ok(source) = std::fs::read_to_string(path) else {
            eprintln!("bravoc: can't read {}", path.display());
            bad = true;
            continue;
        };
        let beside = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        // (Beside the program, or else among the kernel's parts: what unpacks is the PDF
        // reader's and the history's both.)
        let parts = beside.canonicalize().ok().and_then(|b| b.ancestors().map(|a| a.join("src/parts")).find(|p| p.is_dir())).unwrap_or_else(|| beside.clone());
        let mut find = |used: &str| std::fs::read_to_string(beside.join(format!("{}.bravo", used))).or_else(|_| std::fs::read_to_string(parts.join(format!("{}.bravo", used)))).map_err(|_| format!("there's no `{}.bravo` beside the program", used));
        let alone = args[k - 1] == "--alone";
        let compiled = if alone { bravo::compile_alone(&source, &name, &mut find) } else { bravo::compile_for(&source, &name, &mut find, false) };
        let mut code = match compiled {
            Ok(code) => code,
            Err(problems) => {
                for p in problems {
                    eprintln!("bravoc: {}: line {}: {}", path.display(), bravo::line_of(p.line), p.message);
                }
                bad = true;
                continue;
            }
        };
        // (Made where it can't run: it's put nowhere, and kept as bytes.)
        let mut machine = Vec::new();
        let mut known = Vec::new();
        if alone {
            match bravo::alone::made(processor, lay, &mut code) {
                Ok(part) => (machine, known) = (part.machine.clone(), bravo::alone::as_rust(&name, &part, lay).into_bytes()),
                Err((line, why)) => {
                    eprintln!("bravoc: {}: line {}: {}", path.display(), bravo::line_of(line), why);
                    bad = true;
                    continue;
                }
            }
        } else {
            bravo::native::make_named(processor, lay, &mut code, &mut |bytes| {
                machine = bytes.to_vec();
                Some(0x1000)
            });
        }
        // (The machine code is carried once, among the kernel's code: the program says only
        // how long it is and a sum of its bytes.)
        let made = bravo::image::to_bytes_for(&code, (!machine.is_empty()).then_some(&machine[..]), processor, lay, !packed);
        // (Packing takes a second or two, and what's packed is kept beside it, to see whether
        // there's anything new to pack.)
        let small = if packed && !std::fs::read(out.join(format!("{}.image", name))).is_ok_and(|was| was == made && out.join(format!("{}.packed", name)).exists()) { flate::deflate(&made) } else { Vec::new() };
        let files = match (packed, small.is_empty()) {
            (false, _) if alone => vec![("bravo-made", &made), ("code", &machine), ("rs", &known)],
            (false, _) => vec![("bravo-made", &made), ("code", &machine)],
            (true, false) => vec![("packed", &small), ("image", &made)],
            (true, true) => Vec::new(),
        };
        for (ending, bytes) in files {
            let target = out.join(format!("{}.{}", name, ending));
            if std::fs::read(&target).ok().as_ref() != Some(bytes) {
                if let Err(e) = std::fs::write(&target, bytes) {
                    eprintln!("bravoc: {}: {}", target.display(), e);
                    bad = true;
                }
            }
        }
        println!("bravoc: {} ({} lines) made ready for {}: {} bytes, {} of them machine code", name, source.lines().count(), processor, made.len(), machine.len());
    }
    std::process::exit(bad as i32);
}
