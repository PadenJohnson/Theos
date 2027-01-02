//! A program's text made into what's run: read (`lex`, `parse`) with the files it uses brought
//! in, checked (`check`) and made instructions (`lower`); or what's wrong with it.

use alloc::string::String;
use alloc::vec::Vec;

use super::{ast, check, code, file_of, fmt, kit, lex, line_of, lower, parse, shade, Problem, LINE_BITS};

/// The most files a program can use.
const FILES_MOST: usize = 60;

/// A program's text read into its tree (the first thing wrong with how it's written, if
/// anything is).
pub fn read(source: &str) -> Result<ast::Program, Problem> {
    parse::program(lex::lex(source, 1, 1)?)
}

/// A program's text in the standard form.
pub fn format(source: &str) -> Result<String, Problem> {
    Ok(fmt::program(&read(source)?))
}

/// A program's text checked and made ready to run, or what was found wrong with it (the first
/// thing, if it can't be read; otherwise the first twenty-five). For a program by itself:
/// one that uses other files is told there's nowhere to look for them.
pub fn compile(source: &str) -> Result<code::Code, Vec<Problem>> {
    compile_with(source, "", &mut |_| Err(String::from("there's nowhere here to look for a program's other files")))
}

/// A file's name as a program says it, as files are told apart: without `.bravo`, and
/// whatever its capitals.
fn file_key(name: &str) -> String {
    let name = name.trim();
    // (Looked at by `get`: six bytes from the end may be the middle of a letter, and to cut a
    // name there stopped whatever was compiling. Found 30 December 2026 by the compiler in
    // Bravo's check, with `use "ééé...z"`.)
    let name = if name.len() > 6 && name.get(name.len() - 6..).is_some_and(|end| end.eq_ignore_ascii_case(".bravo")) { &name[..name.len() - 6] } else { name };
    name.to_lowercase()
}

/// The same for a program in several files: `name` is the program's own file's, and `find`
/// gives the text of a file it uses (by its name, without `.bravo`), or says why it can't.
///
/// A used file's records, choices, functions and `let`s become the program's, as if they
/// were written in it; its `main`, if it has one for trying it out by itself, is left
/// behind. A file is brought in once however many of the files use it, and files may use
/// one another.
pub fn compile_with(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<code::Code, Vec<Problem>> {
    compile_for(source, name, find, false)
}

/// The same, and `stepping`: made to be stepped through a line at a time. Whoever runs it
/// is then told at every line (`Host::line`), and may stop it there and look at what its
/// names hold. Such a program does everything a little slower, and none of it is made into
/// machine code or shared out over the cores (so that one line at a time means what it
/// says).
pub fn compile_for(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>, stepping: bool) -> Result<code::Code, Vec<Problem>> {
    compile_then(source, name, find, stepping, &mut |_| Ok(()))
}

/// The same as far as the checker goes: the program as the checker made it, before its
/// instructions are made (for holding another checker to this one: `tools/bravotest`'s
/// `compiler`, which has the compiler in Bravo do the same).
pub fn check_with(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<code::Code, Vec<Problem>> {
    compile_as(source, name, find, false, &mut |_| Ok(()), false, false)
}

/// The same for one of Theos's own parts that stand alone: nothing but whole numbers, the
/// words of `memory` and its own functions, made into machine code that asks nobody anything
/// (`native::alone`), so that what everything else rests on can be written in Bravo: the
/// kernel's memory (`src/parts/heap.bravo`). `memory`'s words are the processor's own
/// instructions here, at any address at all: only Theos's own build asks for this.
pub fn compile_alone(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<code::Code, Vec<Problem>> {
    compile_as(source, name, find, false, &mut |_| Ok(()), true, true)
}

/// And that as far as the checker goes.
pub fn check_alone_with(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<code::Code, Vec<Problem>> {
    compile_as(source, name, find, false, &mut |_| Ok(()), false, true)
}

/// A shader: a program whose `corner` and `colour` are made into the instructions a
/// graphics chip's driver is handed (`shade.rs`), besides being a program like any other,
/// which is given back too (so a shader can be run, stepped through and tried as one).
pub fn shader(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<(shade::Shader, code::Code), Vec<Problem>> {
    let mut made = None;
    let code = compile_then(source, name, find, false, &mut |code| {
        made = Some(shade::make(code)?);
        Ok(())
    })?;
    match made {
        Some(shader) => Ok((shader, code)),
        None => Err(alloc::vec![Problem::new(1, 1, "Bravo itself went wrong here (a shader that wasn't made)")]),
    }
}

/// (`checked`: asked with the program once it has passed the checker, while its functions
/// still have their lines; what it says is wrong is a problem like the checker's.)
fn compile_then(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>, stepping: bool, checked: &mut dyn FnMut(&code::Code) -> Result<(), Problem>) -> Result<code::Code, Vec<Problem>> {
    compile_as(source, name, find, stepping, checked, true, false)
}

/// (`lowered`: with its instructions made. `alone`: one that stands alone.)
fn compile_as(source: &str, name: &str, find: &mut dyn FnMut(&str) -> Result<String, String>, stepping: bool, checked: &mut dyn FnMut(&code::Code) -> Result<(), Problem>, lowered: bool, alone: bool) -> Result<code::Code, Vec<Problem>> {
    use ast::ItemKind;
    let mut tree = read(source).map_err(|p| alloc::vec![p])?;
    let mut files: Vec<String> = alloc::vec![file_key(name)];
    let mut problems: Vec<Problem> = Vec::new();
    let mut k = 0;
    while k < tree.items.len() {
        let (line, wanted) = match &tree.items[k].kind {
            ItemKind::UseFile { name } => (tree.items[k].line, name.clone()),
            _ => {
                k += 1;
                continue;
            }
        };
        k += 1;
        let key = file_key(&wanted);
        if files.contains(&key) {
            continue;
        }
        if kit::file_name(&key).is_none() {
            problems.push(Problem::new(line, 1, alloc::format!("\"{}\" can't be a file's name (a program's other files are beside it, and are used by their names alone)", wanted)));
            continue;
        }
        if files.len() > FILES_MOST {
            problems.push(Problem::new(line, 1, alloc::format!("a program can use {} files at the most", FILES_MOST)));
            break;
        }
        let text = match find(&key) {
            Ok(text) => text,
            Err(why) => {
                problems.push(Problem::new(line, 1, alloc::format!("`{}` can't be used: {}", wanted.trim(), why)));
                continue;
            }
        };
        let tag = (files.len() as u32) << LINE_BITS;
        files.push(key);
        match lex::lex(&text, tag + 1, 1).and_then(parse::program) {
            Err(p) => problems.push(p),
            Ok(used) => {
                let mut said = false;
                for item in used.items {
                    match &item.kind {
                        // (Its own way of being tried out by itself.)
                        ItemKind::Function(f) if f.name == "main" => {}
                        ItemKind::App { .. } | ItemKind::State { .. } | ItemKind::Window { .. } => {
                            if !said {
                                problems.push(Problem::new(item.line, 1, "this file is an app, and an app can't be used by another program: put what's to be shared in a file of its own"));
                                said = true;
                            }
                        }
                        _ => tree.items.push(item),
                    }
                }
            }
        }
    }
    let apart = |mut problems: Vec<Problem>, files: &[String]| {
        problems.sort_by_key(|p| (p.line, p.col));
        problems.truncate(check::MOST);
        for p in &mut problems {
            let file = file_of(p.line);
            if file > 0 {
                p.file = files.get(file).map(|f| alloc::format!("{}.bravo", f));
            }
            p.line = line_of(p.line);
        }
        problems
    };
    if !problems.is_empty() {
        return Err(apart(problems, &files));
    }
    match if alone { check::check_alone(&tree) } else { check::check(&tree) } {
        Ok(mut code) => {
            code.files = files;
            code.stepping = stepping;
            if let Err(problem) = checked(&code) {
                return Err(apart(alloc::vec![problem], &code.files));
            }
            if lowered {
                lower::lower(&mut code);
            }
            Ok(code)
        }
        Err(problems) => Err(apart(problems, &files)),
    }
}
