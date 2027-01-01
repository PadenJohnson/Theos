//! What Theos says of the state of its sources it was built from, for the history of what's
//! changed on Theos itself to go on from (`src/parts/history.bravo`): made by the build
//! (build.rs takes this file in), and for the check (`historycheck.rs`).
//!
//! Lines: `commit ID`; `when SECONDS ZONE`; for each list of files on the way to the sources
//! Theos carries `tree ID WAY` (`.` for the top one), and under it a line for each thing in it,
//! after a space, as `git ls-tree` has it; `file NAME ID WAY` for each source carried, `ID` being
//! what git calls it as it's carried (in a tree that isn't saved that may not be what the lists
//! say); and `before ID` for each state before this one, newest first. No state's words, and
//! nobody's name.

use std::path::Path;
use std::process::Command;

/// The lists of files on the way to the sources.
pub const LISTS: [&str; 8] = [".", "src", "src/parts", "src/pdf", "src/media", "apps", "apps/docs", "apps/docs/src"];

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").current_dir(dir).args(args).output().ok().filter(|o| o.status.success())?;
    String::from_utf8(out.stdout).ok()
}

/// (`files`: each source carried, its name and its way from `dir`.) Nothing where git has no
/// state to say.
pub fn base(dir: &Path, files: &[(String, String)]) -> Option<String> {
    let mut out = format!("commit {}", git(dir, &["rev-parse", "HEAD"])?);
    out += &git(dir, &["log", "-1", "--format=when %ct %cd", "--date=format:%z"])?;
    for way in LISTS {
        let name = if way == "." { String::from("HEAD:") } else { format!("HEAD:{}", way) };
        // (Not there: a tree without it.)
        let Some(id) = git(dir, &["rev-parse", "--verify", "-q", &name]) else { continue };
        out += &format!("tree {} {}\n", id.trim(), way);
        for line in git(dir, &["ls-tree", "-z", &name])?.split('\0').filter(|l| !l.is_empty()) {
            // (`040000`, which git writes in the list itself without the nought.)
            out += &format!(" {}\n", line.strip_prefix('0').unwrap_or(line));
        }
    }
    let mut args = vec!["hash-object", "--no-filters", "--"];
    args.extend(files.iter().map(|f| f.1.as_str()));
    let ids = if files.is_empty() { String::new() } else { git(dir, &args)? };
    for ((name, way), id) in files.iter().zip(ids.lines()) {
        out += &format!("file {} {} {}\n", name, id, way);
    }
    for id in git(dir, &["rev-list", "HEAD"])?.lines().skip(1) {
        out += &format!("before {}\n", id);
    }
    Some(out)
}
