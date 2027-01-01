//! The Terminal's `build`: parts of Theos changed and built on the computer it runs on.
//!
//! `build sources` puts the sources of Theos's parts in Bravo into the folder Theos source
//! of Theos storage. They're changed there like any Bravo program (`edit`), and `build` has
//! Theos make the parts that use a changed file, and use them, now and from the next start
//! on (`src/own.rs`, which says what such a part is held to). What's to be done about each
//! file, when the person or a newer Theos or both have changed it, is worked out by a Bravo
//! program the Terminal carries (`PLAN`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fs::DirEntry;
use crate::terminal::Io;
use theos_app::abi::{own as op, wire};

/// The folder at the top of Theos storage, and the file in it that says what Theos carried
/// when it was filled.
pub const FOLDER: &str = "Theos source";
pub const NOTED: &str = "from.txt";

/// What's to be done about each file (kept with the language's own tests, where
/// `run/terminal_build.bravo` holds it to what it should say).
const PLAN: [(&str, &str); 1] = [("terminal_build", include_str!("../../../tools/bravotest/tests/used/terminal_build.bravo"))];

const NOT_HERE: &str = "this Theos doesn't build parts of itself";

pub fn message(e: crate::fs::FsError) -> String {
    String::from(e.message())
}

/// Theos asked something: what it said, or why it wasn't done.
pub fn ask(w: &mut wire::W) -> Result<String, String> {
    match theos_app::own(&w.0) {
        Some((0, why)) => Err(why),
        Some((_, said)) => Ok(said),
        None => Err(String::from(NOT_HERE)),
    }
}

/// The sources Theos carries: a line each, its name and a sum of its bytes.
pub fn theos_has() -> Result<Vec<String>, String> {
    Ok(ask(wire::W::new().u8(op::LIST))?.lines().map(String::from).collect())
}

pub fn state() -> Result<String, String> {
    ask(wire::W::new().u8(op::STATE))
}

pub fn allow() -> Result<String, String> {
    ask(wire::W::new().u8(op::ASK))
}

pub fn off() -> Result<String, String> {
    ask(wire::W::new().u8(op::OFF))
}

/// The folder, what's in it, and its files as `PLAN` is given them.
pub struct Folder {
    pub dir: DirEntry,
    pub inside: Vec<DirEntry>,
    pub noted: Vec<String>,
    pub here: Vec<String>,
}

pub fn stem(e: &DirEntry) -> Option<&str> {
    e.name.strip_suffix(".bravo").filter(|s| !e.is_dir && !s.is_empty() && !s.contains(' '))
}

pub fn folder(io: &mut Io, make: bool) -> Result<Folder, String> {
    let top = io.storage.root(io.usb).map_err(|_| String::from("Theos storage isn't set up on this computer yet (Files sets it up)"))?;
    let found = io.storage.list(io.usb, &top).map_err(message)?.into_iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case(FOLDER));
    let dir = match found {
        Some(dir) => dir,
        None if make => io.storage.mkdir_in(io.usb, &top, FOLDER).map_err(message)?,
        None => return Err(format!("there's no folder `{}` yet (`build sources` makes it)", FOLDER)),
    };
    let inside = io.storage.list(io.usb, &dir).map_err(message)?;
    let noted = match inside.iter().find(|e| e.name == NOTED) {
        Some(f) => String::from_utf8_lossy(&io.storage.read_file(io.usb, f).map_err(message)?).lines().map(String::from).collect(),
        None => Vec::new(),
    };
    let mut here = Vec::new();
    for e in &inside {
        if let Some(name) = stem(e) {
            here.push(format!("{} {:016x}", name, op::sum(&io.storage.read_file(io.usb, e).map_err(message)?)));
        }
    }
    Ok(Folder { dir, inside, noted, here })
}

/// `PLAN` asked: what to do and with which file, a pair each.
fn plan(function: &str, theos: &[String], f: &Folder) -> Result<Vec<(String, String)>, String> {
    let list = |l: &[String]| {
        let quoted: Vec<String> = l.iter().map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('{', "\\{"))).collect();
        format!("[{}]", quoted.join(", "))
    };
    let source = format!(
        "use \"terminal_build\"\n\nfunction main()\n    let theos: list of text = {}\n    let noted: list of text = {}\n    let here: list of text = {}\n    for each line in {}(theos, noted, here)\n        show line\n    end\nend\n",
        list(theos),
        list(&f.noted),
        list(&f.here),
        function
    );
    let broken = |why: &str| format!("what's to be done with the files couldn't be worked out: {}", why);
    let code = crate::bravorun::compile(&source, "", &crate::bravorun::Beside::Carried(&PLAN)).map_err(|p| broken(p.first().map_or("", |p| p.message.as_str())))?;
    let mut run = crate::bravorun::Runner::with(code, "", crate::bravo::run::Limits { native: false, ..crate::bravorun::LIMITS }, false);
    let mut shown = Vec::new();
    for _ in 0..500 {
        let going = run.turn(20);
        shown.append(&mut run.take().1);
        if !going {
            break;
        }
    }
    match run.ended() {
        Some(Ok(_)) => {}
        Some(Err(s)) => return Err(broken(&s.message)),
        None => return Err(broken("it took too long")),
    }
    Ok(shown.iter().filter_map(|l| l.split_once(' ')).map(|(what, name)| (String::from(what), String::from(name))).collect())
}

/// `build sources`, a few files each turn.
pub struct Fetch {
    folder: Folder,
    theos: Vec<String>,
    todo: Vec<(String, String)>,
    done: usize,
    wrote: usize,
    /// The ones the person changed: left as they are; and those Theos changed too.
    kept: Vec<String>,
    beside: Vec<String>,
}

impl Fetch {
    pub fn new(io: &mut Io) -> Result<Fetch, String> {
        let theos = theos_has()?;
        let folder = folder(io, true)?;
        // (With a history the two can be put together, line by line, where both changed a file.)
        if !folder.noted.is_empty() && folder.noted != theos && folder.inside.iter().any(|e| e.name == crate::history::KEPT) {
            return Err(String::from("this Theos's sources are newer than the folder's, and there's a history of what you changed: `history update` puts the two together"));
        }
        let todo = plan("to_fetch", &theos, &folder)?;
        Ok(Fetch { folder, theos, todo, done: 0, wrote: 0, kept: Vec::new(), beside: Vec::new() })
    }

    /// How far it is, in hundredths.
    pub fn percent(&self) -> usize {
        self.done * 100 / self.todo.len().max(1)
    }

    fn put(&mut self, io: &mut Io, name: &str, data: &[u8]) -> Result<(), String> {
        let old = self.folder.inside.iter().find(|e| e.name == name);
        io.storage.save_file(io.usb, &self.folder.dir, old, name, data).map_err(|e| format!("{}: {}", name, message(e)))?;
        Ok(())
    }

    /// A little more of it: true once it's all done.
    pub fn step(&mut self, io: &mut Io) -> Result<bool, String> {
        let start = theos_app::cpu::now_us();
        while let Some((what, name)) = self.todo.get(self.done).cloned() {
            match what.as_str() {
                "write" | "beside" => {
                    let text = ask(wire::W::new().u8(op::SOURCE).str(&name))?;
                    let file = if what == "write" { format!("{}.bravo", name) } else { format!("{} (Theos's own).txt", name) };
                    self.put(io, &file, text.as_bytes())?;
                    self.wrote += 1;
                    if what == "beside" {
                        self.beside.push(name);
                    }
                }
                "keep" => self.kept.push(name),
                _ => {}
            }
            self.done += 1;
            if theos_app::cpu::now_us() - start > 12_000 {
                return Ok(false);
            }
        }
        // (Last, so that a folder only half filled still says what it was filled from before.)
        let noted = self.theos.join("\n") + "\n";
        self.put(io, NOTED, noted.as_bytes())?;
        Ok(true)
    }

    /// What was done, in lines.
    pub fn said(&self) -> Vec<String> {
        let mut out = alloc::vec![format!("{} has Theos's {} source files ({} written just now)", FOLDER, self.theos.len(), self.wrote)];
        if !self.kept.is_empty() {
            out.push(format!("changed by you, and left so: {}", self.kept.join(", ")));
        }
        for name in &self.beside {
            out.push(format!("{}: you changed it, and this Theos has a newer one. Yours is as it was; Theos's is beside it, as `{} (Theos's own).txt`: put into yours what you want of it before you build", name, name));
        }
        out
    }
}

/// `build`: what's changed in the folder, to be made part of Theos.
pub struct Build {
    request: wire::W,
    /// The files that go into it, and what there is to say about others.
    pub names: Vec<String>,
    pub notes: Vec<String>,
    /// Nothing to be used: every part made again, and held to the one Theos carries; or
    /// everything in use tried.
    pub check: bool,
    /// What's said while it goes on.
    pub doing: &'static str,
}

impl Build {
    /// (`anyway`: used whatever comes of trying it.)
    pub fn new(io: &mut Io, anyway: bool) -> Result<Build, String> {
        let theos = theos_has()?;
        let f = folder(io, false)?;
        let (mut names, mut notes, mut clash) = (Vec::new(), Vec::new(), Vec::new());
        for (what, name) in plan("to_build", &theos, &f)? {
            match what.as_str() {
                "yours" => names.push(name),
                "older" => notes.push(format!("{}: the folder has it as an older Theos did; Theos's own is used (`build sources` fetches it)", name)),
                _ => clash.push(name),
            }
        }
        if !clash.is_empty() {
            return Err(format!("{}: changed here, and newer in this Theos as well. `build sources` puts Theos's own beside yours, to settle which it's to be; or, if you've saved a `history`, `history update` puts the two together", clash.join(", ")));
        }
        let mut request = wire::W::new();
        request.u8(if anyway { op::ANYWAY } else { op::BUILD }).u32(names.len() as u32);
        for name in &names {
            let file = f.inside.iter().find(|e| stem(e) == Some(name)).ok_or("a file has gone")?;
            let data = io.storage.read_file(io.usb, file).map_err(message)?;
            if core::str::from_utf8(&data).is_err() {
                return Err(format!("{}.bravo isn't text", name));
            }
            request.str(name).bytes(&data);
        }
        Ok(Build { request, names, notes, check: false, doing: "building" })
    }

    /// `build check`.
    pub fn check() -> Build {
        let mut request = wire::W::new();
        request.u8(op::CHECK);
        Build { request, names: Vec::new(), notes: Vec::new(), check: true, doing: "making every part of Theos again" }
    }

    /// `build test`.
    pub fn test() -> Build {
        let mut request = wire::W::new();
        request.u8(op::TEST);
        Build { request, names: Vec::new(), notes: Vec::new(), check: true, doing: "trying every part of Theos" }
    }

    /// Theos makes them for as long as this is asked, and uses them once all are made: how far
    /// it is, what it did in the end, or what's wrong with them.
    pub fn make(&mut self) -> Result<Going, String> {
        let said = theos_app::own(&self.request.0);
        self.request = wire::W::new();
        self.request.u8(op::GO);
        match said {
            Some((2, how)) => Ok(Going::On(how)),
            Some((1, said)) => Ok(Going::Done(said)),
            Some((_, why)) => Err(why),
            None => Err(String::from(NOT_HERE)),
        }
    }

    /// It isn't wanted any more.
    pub fn stop(&self) {
        theos_app::own(&[op::STOP]);
    }
}

/// How a building goes: on (how far, in hundredths, and what was just made), or done (what
/// was).
pub enum Going {
    On(String),
    Done(String),
}
