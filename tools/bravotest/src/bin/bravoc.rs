//! Bravo made ready ahead of time, for the kernel's parts written in Bravo (`src/parts`):
//! each program read, checked, turned into instructions, and given machine code for the
//! processor named, then written as the bytes Theos reads a program made ready back from
//! (`src/bravo/image.rs`), with its machine code beside them in a file of its own, which
//! the kernel carries among its code (`src/parts.rs`). The kernel's build script runs it
//! (`build.rs`), for the kernel it's building; the kernel has no compiler of its own.
//!
//!   bravoc aarch64|x86_64 OUT_DIR FILE.bravo...
//!
//! For each FILE, NAME.bravo-made (the program, saying only how long its machine code is and
//! a sum of its bytes) and NAME.code (the machine code; empty if it has none) in OUT_DIR,
//! written only when they've changed. The machine code is made for values laid out as they
//! are here; a kernel whose values aren't laid out the same runs the part without it (the
//! bytes say which layout it was made for).

use std::path::Path;

use bravotest::bravo;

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
    for file in &args[2..] {
        let path = Path::new(file);
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let Ok(source) = std::fs::read_to_string(path) else {
            eprintln!("bravoc: can't read {}", path.display());
            bad = true;
            continue;
        };
        let beside = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let compiled = bravo::compile_for(&source, &name, &mut |used| std::fs::read_to_string(beside.join(format!("{}.bravo", used))).map_err(|_| format!("there's no `{}.bravo` beside the program", used)), false);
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
        bravo::native::make_named(processor, lay, &mut code, &mut |bytes| {
            machine = bytes.to_vec();
            Some(0x1000)
        });
        // (The machine code is carried once, among the kernel's code: the program says only
        // how long it is and a sum of its bytes.)
        let made = bravo::image::to_bytes_for(&code, (!machine.is_empty()).then_some(&machine[..]), processor, lay, true);
        for (ending, bytes) in [("bravo-made", &made), ("code", &machine)] {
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
