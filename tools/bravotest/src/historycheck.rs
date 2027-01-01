//! The history of Theos's sources (`src/parts/history*.bravo`, with `packing.bravo` and
//! `unpacking.bravo`): what it packs held to the bytes Theos's Rust packer gives
//! (`src/flate.rs`); and the names, lists, states and bundles held to git itself, both ways:
//! git's bundles of made-up histories read, and the bundles written here verified, fetched and
//! looked through by git.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::host_parts::{given, run_with, Counted, Items, Value};
use crate::historybase;
use crate::six::Dice;
use crate::Score;

/// Nobody to ask: the history's files are told everything they work on.
struct Quiet;

impl bravotest::bravo::run::Host for Quiet {
    fn show(&mut self, _line: &str) {}
    fn carry_on(&mut self) -> bool {
        true
    }
}

/// What only the check asks for: a program round the history's files.
const PIECES: &str = r#"
use "packing"
use "unpacking"
use "history_store"
use "history_lines"

function told_changes(a: list of text, b: list of text) returns list of list of whole
    var out: list of list of whole = []
    for each c in changes_of(a, b)
        add(change out, [c.at, c.gone, c.here, c.come])
    end
    return out
end

function put_together(base: list of text, a: list of text, b: list of text) returns Together
    return together(base, a, b, "a", "b")
end

function shown_lines(a: list of text, b: list of text) returns list of text
    return changes_shown(a, b, 2)
end

function one_of(d: list of byte, at: whole) returns Unwrapped
    return unwrapped(d, at, 1_000_000_000)
end

function name_given(kind: whole, d: list of byte) returns text
    return name_of(kind, d)
end

record Told
    ids: list of text
    kinds: list of whole
    things: list of list of byte
    outside: list of text
    newest: text
    wrong: text
    lost: whole
end

function told(h: Held) returns Told
    return Told(
        ids: h.ids,
        kinds: h.kinds,
        things: h.things,
        outside: h.outside,
        newest: h.newest,
        wrong: h.wrong,
        lost: h.lost,
    )
end

function ready_name(d: list of byte) returns list of byte
    return sha1_of(d)
end

-- A bundle read: what it may be told as different from is in another.
function read_one(d: list of byte, other: list of byte) returns Told
    var known = nothing_held()
    if count(other) > 0 then
        known = bundle_read(other, nothing_held())
    end
    return told(bundle_read(d, known))
end

-- Read, and written again.
function read_and_written(d: list of byte) returns list of byte
    var h = bundle_read(d, nothing_held())
    return bundle_of(change h)
end

-- Every list and state read and written again: the names of those that aren't the same after.
function written_again(d: list of byte) returns list of text
    let h = bundle_read(d, nothing_held())
    var out: list of text = []
    for k from 1 to count(h.ids)
        if h.kinds[k] is a_list then
            if name_of(a_list, list_bytes(entries_in(h.things[k]))) is not h.ids[k] then
                add(change out, h.ids[k])
            end
        else if h.kinds[k] is a_state then
            if name_of(a_state, state_bytes(state_from(h.ids[k], h.things[k]))) is not h.ids[k] then
                add(change out, h.ids[k])
            end
        end
    end
    return out
end
"#;

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

fn taken(v: &Value) -> Vec<u8> {
    match v {
        Value::Bytes(b) => b.0.clone(),
        Value::List(l) => l.0.iter().map(|x| x.whole() as u8).collect(),
        _ => Vec::new(),
    }
}

fn items(v: &Value) -> Vec<Value> {
    match v {
        Value::List(l) => l.0.clone(),
        _ => Vec::new(),
    }
}

fn texts(t: &[&str]) -> Value {
    Value::List(Counted::new(Items(t.iter().map(|t| Value::Text(Counted::new(String::from(*t)))).collect())))
}

fn ask(function: &str, args: Vec<Value>) -> Result<Value, String> {
    run_with("history_pieces", function, args, &mut Quiet)
}

/// Bytes of a kind that packing meets: letters, a program's text, runs, anything.
fn made_up(d: &mut Dice, long: usize) -> Vec<u8> {
    let kind = d.below(6);
    let mut out: Vec<u8> = Vec::with_capacity(long + 300);
    let words = ["function ", "returns ", "list of byte", "whole", "\n    ", "end\n", "let ", "var ", " is ", "the ", "history"];
    while out.len() < long {
        match kind {
            0 => out.push(d.next() as u8),
            1 => out.extend_from_slice(d.pick(&words).as_bytes()),
            2 => {
                let b = d.next() as u8;
                out.extend(std::iter::repeat_n(b, 1 + d.below(600) as usize));
            }
            3 if out.len() > 4 => {
                // (Something from before, from near or from as far as it may be.)
                let back = 1 + d.below((out.len() as u64).min(33_000)) as usize;
                let n = 1 + d.below(300) as usize;
                for _ in 0..n {
                    out.push(out[out.len() - back]);
                }
                out.push(d.next() as u8);
            }
            4 => out.push(b"aaaaabbbccd e"[d.below(13) as usize]),
            5 => {
                // (Bytes that come as often as each other's doubled: the longest codes.)
                let n = d.next().trailing_zeros().min(29);
                out.push(n as u8 * 7);
            }
            _ => out.push(d.next() as u8 & 0x1f),
        }
    }
    out.truncate(long);
    out
}

/// Packed here and by the Rust: the same bytes; then several in a row unpacked again.
fn packing(rounds: usize) -> Result<(usize, usize), String> {
    let mut d = Dice(0x8a_c4_1d_07_11);
    let mut all: Vec<Vec<u8>> = (0..12).map(|n| vec![b'x'; n]).collect();
    for long in [257, 258, 259, 260, 32_767, 32_768, 32_769, 65_535, 65_536, 65_537, 70_000] {
        all.push(made_up(&mut d, long));
        all.push(vec![7; long]);
        all.push((0..long).map(|_| d.next() as u8).collect());
    }
    for _ in 0..rounds {
        let most = *d.pick(&[40, 400, 4_000, 40_000, 120_000]);
        let long = d.below(most) as usize;
        all.push(made_up(&mut d, long));
    }
    for name in ["history_store", "compiler_make", "menuui"] {
        all.push(std::fs::read(crate::host_parts::home().join(format!("../../src/parts/{}.bravo", name))).unwrap_or_default());
    }
    let mut total = 0;
    for (n, one) in all.iter().enumerate() {
        let (here, was) = (taken(&ask("packed", vec![bytes(one)])?), bravotest::flate::deflate_zlib(one));
        if here != was {
            if let Ok(f) = std::env::var("HISTORY_KEEP") {
                let _ = std::fs::write(f, one);
            }
            let at = here.iter().zip(&was).position(|(a, b)| a != b).unwrap_or(here.len().min(was.len()));
            return Err(format!("piece {} ({} bytes): {} bytes packed here and {} by the Rust, different from byte {} on", n, one.len(), here.len(), was.len(), at));
        }
        // (With something before it and after it.)
        let mut row = vec![1, 2, 3];
        row.extend_from_slice(&was);
        row.extend_from_slice(&[9; 25]);
        let back = ask("one_of", vec![bytes(&row), Value::Whole(4)])?;
        let (got, next, good) = (back.field(0).map(taken).unwrap_or_default(), back.field(1).map_or(0, |v| v.whole()), matches!(back.field(2), Some(Value::Truth(true))));
        if got != *one || next as usize != 4 + was.len() || !good {
            return Err(format!("piece {} ({} bytes): unpacked into {} bytes, good: {}, and the next begins at {} and not at {}", n, one.len(), got.len(), good, next, 4 + was.len()));
        }
        // (And damaged: the program never stopped.)
        if was.len() > 8 {
            let at = d.below(was.len() as u64) as usize;
            row[3 + at] ^= 1 << d.below(8);
            let back = ask("one_of", vec![bytes(&row), Value::Whole(4)])?;
            // (What the Rust makes of it: now and then the sum fits something else.)
            let rust = bravotest::flate::inflate_zlib(&row[3..], usize::MAX).ok();
            let here = matches!(back.field(2), Some(Value::Truth(true))).then(|| back.field(0).map(taken).unwrap_or_default());
            if here != rust {
                return Err(format!("piece {}: damaged at {}, it's {:?} bytes here and {:?} by the Rust", n, at, here.map(|b| b.len()), rust.map(|b| b.len())));
            }
        }
        total += one.len();
    }
    Ok((all.len(), total))
}

// ---- lines -----------------------------------------------------------------------------------------

/// Lines of few kinds, so that many are the same.
fn some_lines(d: &mut Dice, most: u64, kinds: u64) -> Vec<String> {
    (0..d.below(most)).map(|_| if kinds < 1000 && d.below(5) == 0 { String::from("end") } else { format!("line {}", d.below(kinds)) }).collect()
}

/// The same with runs of lines taken out, put in, changed and moved.
fn changed(l: &[String], d: &mut Dice, kinds: u64, times: u64) -> Vec<String> {
    let mut out = l.to_vec();
    for _ in 0..times {
        let at = d.below(out.len() as u64 + 1) as usize;
        let n = (1 + d.below(4) as usize).min(out.len() - at);
        match d.below(4) {
            0 => {
                out.drain(at..at + n);
            }
            1 => {
                let moved: Vec<String> = out.drain(at..at + n).collect();
                let to = d.below(out.len() as u64 + 1) as usize;
                out.splice(to..to, moved);
            }
            2 if at < out.len() => out[at] = format!("line {}", d.below(kinds)),
            _ => {
                let fresh = some_lines(d, 6, kinds);
                out.splice(at..at, fresh);
            }
        }
    }
    out
}

fn listed(l: &[String]) -> Value {
    Value::List(Counted::new(Items(l.iter().map(|t| Value::Text(Counted::new(t.clone()))).collect())))
}

fn lines_of(v: Option<&Value>) -> Vec<String> {
    v.map(items).unwrap_or_default().iter().map(|t| String::from(t.text())).collect()
}

/// The most lines two texts have in common, in order.
fn in_common(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut corner = 0;
        for (k, y) in b.iter().enumerate() {
            let up = row[k + 1];
            row[k + 1] = if x == y { corner + 1 } else { up.max(row[k]) };
            corner = up;
        }
    }
    row[b.len()]
}

/// What's different is right, the least there can be, put low, and shown as it is.
fn differences(rounds: usize) -> Result<(usize, usize), String> {
    let mut d = Dice(0x11_0e_5);
    let mut found = 0;
    for n in 0..rounds {
        let most = *d.pick(&[4, 12, 60, 300]);
        let kinds = *d.pick(&[2, 8, 200, 100_000]);
        let a = some_lines(&mut d, most, kinds);
        let times = 1 + d.below(8);
        let b = if d.below(5) == 0 { some_lines(&mut d, most, kinds) } else { changed(&a, &mut d, kinds, times) };
        let wrong = |why: &str| Err(format!("pair {}: {}\n{:?}\n{:?}", n, why, a.iter().take(40).collect::<Vec<_>>(), b.iter().take(40).collect::<Vec<_>>()));
        let said: Vec<Vec<usize>> = items(&ask("told_changes", vec![listed(&a), listed(&b)])?).iter().map(|c| items(c).iter().map(|x| x.whole() as usize).collect()).collect();
        let (mut x, mut y, mut same) = (1, 1, 0);
        for (k, c) in said.iter().enumerate() {
            let [at, gone, here, come] = c[..] else { return wrong("not four numbers") };
            if at < x || here < y || at - x != here - y || (k > 0 && at == x) || gone + come == 0 || at + gone > a.len() + 1 || here + come > b.len() + 1 || a[x - 1..at - 1] != b[y - 1..here - 1] {
                return wrong(&format!("{:?} can't be", said));
            }
            same += at - x;
            (x, y) = (at + gone, here + come);
            if (gone == 0 && y <= b.len() && b[here - 1] == b[y - 1]) || (come == 0 && x <= a.len() && a[at - 1] == a[x - 1]) {
                return wrong(&format!("{:?} could be put lower", c));
            }
        }
        if a[x - 1..] != b[y - 1..] {
            return wrong("the end isn't the same");
        }
        same += a.len() + 1 - x;
        if same != in_common(&a, &b) {
            return wrong(&format!("{} lines left as they are, and {} could be", same, in_common(&a, &b)));
        }
        // (Shown: what's gone and come, each as it is, and nothing said twice.)
        let shown = lines_of(Some(&ask("shown_lines", vec![listed(&a), listed(&b)])?));
        let (mut at, mut next) = (0, 0);
        for l in &shown {
            if let Some(k) = l.strip_prefix("line ").and_then(|l| l.strip_suffix(':')) {
                let k: usize = k.parse().map_err(|_| l.clone())?;
                if k <= at {
                    return wrong(&format!("shown out of order: {:?}", shown));
                }
                at = k - 1;
            } else if let Some(t) = l.strip_prefix("- ") {
                next += 1;
                if said.iter().flat_map(|c| &a[c[0] - 1..c[0] - 1 + c[1]]).nth(next - 1).map(String::as_str) != Some(t) {
                    return wrong(&format!("shown as gone: {:?}", l));
                }
            } else {
                at += 1;
                let new = said.iter().any(|c| (c[2]..c[2] + c[3]).contains(&at));
                if b.get(at - 1).map(String::as_str) != Some(&l[2..]) || l.starts_with('+') != new {
                    return wrong(&format!("shown at {}: {:?}", at, l));
                }
            }
        }
        let (gone, come) = (said.iter().map(|c| c[1]).sum::<usize>(), said.iter().map(|c| c[3]).sum::<usize>());
        if next != gone || shown.iter().filter(|l| l.starts_with("+ ")).count() != come {
            return wrong("not all of it is shown");
        }
        found += said.len();
    }
    Ok((rounds, found))
}

/// Two people's changes put together, as `git merge-file` does it.
fn merges(rounds: usize) -> Result<[usize; 5], String> {
    let r = Repo::new("merges")?;
    let mut d = Dice(0x3e_46_e5);
    let mut c = [0; 5];
    for n in 0..rounds {
        let most = *d.pick(&[12, 60, 200]);
        let kinds = *d.pick(&[30, 100_000]);
        let base = some_lines(&mut d, most, kinds);
        let (i, j) = (1 + d.below(4), 1 + d.below(4));
        let a = changed(&base, &mut d, kinds, i);
        let b = if d.below(8) == 0 { a.clone() } else { changed(&base, &mut d, kinds, j) };
        let twice = [&base, &a, &b].iter().any(|l| {
            let mut all: Vec<&String> = l.iter().collect();
            all.sort();
            all.windows(2).any(|w| w[0] == w[1])
        });
        let whole = |l: &[String]| l.iter().map(|l| format!("{}\n", l)).collect::<String>();
        for (name, l) in [("base", &base), ("a", &a), ("b", &b)] {
            r.write(name, whole(l).as_bytes());
        }
        let out = r.command(&["merge-file", "-p", "a", "base", "b"]).output().map_err(|e| e.to_string())?;
        let (git, clashes) = (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code().unwrap_or(-1));
        let v = ask("put_together", vec![listed(&base), listed(&a), listed(&b)])?;
        let (here, clashed) = (lines_of(v.field(0)), v.field(1).map_or(0, |v| v.whole()));
        // (Each one's own text is in it, clash or no: the other's halves left out.)
        let side = |mine: bool| {
            let (mut out, mut part) = (Vec::new(), 0);
            for l in &here {
                match l.as_str() {
                    "<<<<<<< a" => part = 1,
                    "=======" => part = 2,
                    ">>>>>>> b" => part = 0,
                    _ if part == 0 || (part == 1) == mine => out.push(l.clone()),
                    _ => {}
                }
            }
            out
        };
        c[0] += 1;
        let wrong = |why: &str| Err(format!("merge {}: {}\nbase {:?}\na {:?}\nb {:?}\nhere {:?}\ngit {:?}", n, why, base, a, b, here, git));
        if a == b && here != a {
            return wrong("both the same, and it isn't that");
        }
        match (clashes, clashed) {
            (0, 0) if whole(&here) == git => c[1] += 1,
            (0, 0) => {
                // (Beside a line that's there twice there may be two places for what's put in,
                // and each is right; where no line is there twice, there's one.)
                c[4] += 1;
                if !twice || c[4] > 2 + rounds / 200 {
                    return wrong("put together otherwise");
                }
            }
            (k, m) if k > 0 && m > 0 => {
                c[2] += 1;
                if side(true).len() + side(false).len() < 1 && !(a.is_empty() && b.is_empty()) {
                    return wrong("lost");
                }
            }
            _ if twice => c[3] += 1,
            _ => return wrong("it clashes in one only"),
        }
    }
    Ok(c)
}

// ---- git ----------------------------------------------------------------------------------------

/// A folder for a history of git's, gone when this is.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Result<Repo, String> {
        let at = std::env::temp_dir().join(format!("theos-history-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&at).map_err(|e| e.to_string())?;
        let r = Repo(at);
        r.git(&["init", "-q", "-b", "main"])?;
        Ok(r)
    }

    fn command(&self, args: &[&str]) -> Command {
        // (Nothing of whoever runs the check: no name, no settings, no time but what's given.)
        let mut c = Command::new("git");
        c.current_dir(&self.0).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
        c.env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE");
        for who in ["AUTHOR", "COMMITTER"] {
            c.env(format!("GIT_{}_NAME", who), "Somebody Else").env(format!("GIT_{}_EMAIL", who), "somebody@localhost");
        }
        c
    }

    fn git(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        self.git_told(args, &[])
    }

    fn git_told(&self, args: &[&str], told: &[u8]) -> Result<Vec<u8>, String> {
        use std::io::Write;
        let mut child = self.command(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("git: {}", e))?;
        let (mut to, told) = (child.stdin.take().ok_or("git takes nothing")?, told.to_vec());
        let telling = std::thread::spawn(move || {
            let _ = to.write_all(&told);
        });
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let _ = telling.join();
        if !out.status.success() {
            return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(out.stdout)
    }

    fn said(&self, args: &[&str]) -> Result<String, String> {
        self.git(args).map(|o| String::from_utf8_lossy(&o).trim().to_string())
    }

    fn write(&self, name: &str, what: &[u8]) {
        let at = self.0.join(name);
        let _ = std::fs::create_dir_all(at.parent().unwrap_or(Path::new("/")));
        let _ = std::fs::write(at, what);
    }

    /// Everything kept as it stands, at a time of its own.
    fn commit(&self, words: &str, seconds: u64, zone: &str) -> Result<String, String> {
        self.git(&["add", "-A"])?;
        // (With the sign that says it's seconds: git takes no others past the year 2099.)
        let when = format!("@{} {}", seconds, zone);
        let out = self.command(&["commit", "-q", "--allow-empty", "-m", words]).env("GIT_AUTHOR_DATE", &when).env("GIT_COMMITTER_DATE", &when).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        self.said(&["rev-parse", "HEAD"])
    }

    /// Every thing some states lead to, and not others: its name, kind and bytes.
    fn things(&self, which: &[&str]) -> Result<Vec<(String, i64, Vec<u8>)>, String> {
        let mut args = vec!["rev-list", "--objects", "--no-object-names"];
        args.extend_from_slice(which);
        let names = self.git(&args)?;
        let all = self.git_told(&["cat-file", "--batch"], &names)?;
        let mut out = Vec::new();
        let mut at = 0;
        while at < all.len() {
            let ending = all[at..].iter().position(|b| *b == b'\n').ok_or("git's list stops short")? + at;
            let line = String::from_utf8_lossy(&all[at..ending]).into_owned();
            let w: Vec<&str> = line.split(' ').collect();
            let (kind, long) = (w.get(1).map_or(0, |k| ["commit", "tree", "blob", "tag"].iter().position(|x| x == k).map_or(0, |p| p as i64 + 1)), w.get(2).and_then(|n| n.parse::<usize>().ok()).ok_or(line.clone())?);
            out.push((String::from(w[0]), kind, all[ending + 1..ending + 1 + long].to_vec()));
            at = ending + 1 + long + 1;
        }
        Ok(out)
    }
}

/// A file's text with some of its lines changed, taken out and put in.
fn edited(text: &str, d: &mut Dice) -> String {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    for _ in 0..1 + d.below(5) {
        let at = d.below(lines.len() as u64 + 1) as usize;
        match d.below(4) {
            0 if at < lines.len() => {
                lines.remove(at);
            }
            1 if at < lines.len() => lines[at] = format!("    changed to {}", d.below(1000)),
            _ => {
                for _ in 0..1 + d.below(3) {
                    lines.insert(at, format!("line {} of something new", d.below(100_000)));
                }
            }
        }
    }
    lines.join("\n")
}

/// A made-up history, its files like Theos's own: the states' names, oldest first.
fn history(r: &Repo, d: &mut Dice, states: usize) -> Result<Vec<String>, String> {
    let names = ["src/parts/menuui.bravo", "src/parts/a b.bravo", "src/parts.rs", "src/parts-more/x", "src/pdf/pdf.bravo", "readme", "src/parts/deep/er/still.txt", "src/é.txt"];
    let mut files: Vec<(usize, String)> = Vec::new();
    let mut out = Vec::new();
    for n in 0..states {
        for _ in 0..1 + d.below(3) {
            let k = d.below(names.len() as u64) as usize;
            match files.iter().position(|f| f.0 == k) {
                Some(p) if d.below(9) == 0 && files.len() > 1 => {
                    let _ = std::fs::remove_file(r.0.join(names[k]));
                    files.remove(p);
                }
                Some(p) => files[p].1 = edited(&files[p].1, d),
                None => {
                    let long = d.below(9000) as usize;
                    let fresh = String::from_utf8_lossy(&made_up(&mut Dice(d.next() | 1), long)).replace('\0', "0");
                    files.push((k, if d.below(12) == 0 { String::new() } else { fresh }));
                }
            }
        }
        for (k, text) in &files {
            r.write(names[*k], text.as_bytes());
        }
        out.push(r.commit(&format!("State {}\n\nwith more said: {}, é and\n  a line moved in", n, d.below(99)), 1_790_000_000 + n as u64 * 977, d.pick(&["+0000", "-0700", "+0545"]))?);
    }
    Ok(out)
}

/// What a bundle says, by the part.
fn read(bundle: &[u8], other: &[u8]) -> Result<(Vec<(String, i64, Vec<u8>)>, Vec<String>, String, String, i64), String> {
    let v = ask("read_one", vec![bytes(bundle), bytes(other)])?;
    let f = |k: usize| v.field(k).map(items).unwrap_or_default();
    let things = f(0).iter().zip(&f(1)).zip(&f(2)).map(|((id, kind), b)| (String::from(id.text()), kind.whole(), taken(b))).collect();
    Ok((things, f(3).iter().map(|t| String::from(t.text())).collect(), v.field(4).map_or(String::new(), |t| String::from(t.text())), v.field(5).map_or(String::new(), |t| String::from(t.text())), v.field(6).map_or(0, |n| n.whole())))
}

/// The names the part gives, against `git hash-object`.
fn named() -> Result<usize, String> {
    let r = Repo::new("names")?;
    let mut d = Dice(0x5a_a1_0001);
    let (mut list, mut here) = (String::new(), Vec::new());
    for n in 0..260usize {
        let long = if n < 200 { n } else { d.below(5000) as usize };
        let b: Vec<u8> = (0..long).map(|_| d.next() as u8).collect();
        r.write(&format!("f{}", n), &b);
        list.push_str(&format!("f{}\n", n));
        here.push(String::from(ask("name_given", vec![Value::Whole(3), bytes(&b)])?.text()));
    }
    let said = String::from_utf8_lossy(&r.git_told(&["hash-object", "--no-filters", "--stdin-paths"], list.as_bytes())?).into_owned();
    for (n, (a, b)) in said.lines().zip(&here).enumerate() {
        if a != b {
            return Err(format!("file {}: {} by git and {} here", n, a, b));
        }
    }
    if said.lines().count() != here.len() {
        return Err(String::from("git named fewer"));
    }
    Ok(here.len())
}

/// What a bundle carries, damaged and its sum put right again, so that what's wrong has to be
/// found inside: here and by `git index-pack`, which takes it or doesn't. What's taken by both
/// is the same things. `counts`: taken, refused.
fn inside(r: &Repo, d: &mut Dice, bundle: &[u8], counts: &mut [usize; 2], times: usize) -> Result<(), String> {
    let at = bundle.windows(6).position(|w| w == b"\n\nPACK").ok_or("a bundle with no pack")? + 2;
    let body = bundle.len() - 20;
    for n in 0..times {
        let mut b = bundle[..body].to_vec();
        let what = match n {
            // (The kind of file, its version, how many things it says there are; cut short by
            // so many bytes, or with some more after the last.)
            0..=11 => {
                b[at + n] ^= 1;
                format!("byte {} of the heading", n)
            }
            12..=40 => {
                b.truncate((body - (n - 11)).max(at + 12));
                format!("{} bytes short", n - 11)
            }
            41..=44 => {
                b.extend((0..n - 40).map(|k| k as u8 * 37));
                format!("{} bytes more", n - 40)
            }
            _ => {
                let k = at + 12 + d.below((body - at - 12) as u64) as usize;
                let bit = d.below(8);
                b[k] ^= 1 << bit;
                format!("byte {} of {}, bit {}", k - at, body - at, bit)
            }
        };
        let sum = taken(&ask("ready_name", vec![bytes(&b[at..])])?);
        b.extend_from_slice(&sum);
        let (things, _, newest, wrong, lost) = read(&b, &[])?;
        // (Named for the file it would be: git keeps it in a place of its own and names it.)
        let to = r.0.join(".git").join("tried");
        let _ = std::fs::remove_dir_all(&to);
        let by_git = r.command(&["init", "-q", "--bare", ".git/tried"]).output().is_ok_and(|o| o.status.success()) && r.command(&["-C", ".git/tried", "index-pack", "--stdin"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok_and(|mut c| {
            use std::io::Write;
            if let Some(mut to) = c.stdin.take() {
                let _ = to.write_all(&b[at..]);
            }
            c.wait().is_ok_and(|s| s.success())
        });
        let here = wrong.is_empty() && lost == 0;
        if here != by_git {
            return Err(format!("damaged ({}) and its sum put right: git {} it, and here {:?} with {} lost of {}", what, if by_git { "takes" } else { "refuses" }, wrong, lost, things.len()));
        }
        if here && newest.is_empty() {
            return Err(format!("damaged ({}): taken, with no state", what));
        }
        counts[if here { 0 } else { 1 }] += 1;
    }
    Ok(())
}

/// Git's bundles read, and what's read written for git: histories, things, told as different,
/// bundles damaged.
fn bundles(rounds: usize) -> Result<[usize; 6], String> {
    let mut d = Dice(0xb0_0d_1e_5);
    let mut counts = [0; 6];
    for n in 0..rounds {
        let r = Repo::new(&format!("b{}", n))?;
        let how_many = 2 + d.below(14) as usize;
        let states = history(&r, &mut d, how_many)?;
        let sorted = |mut v: Vec<(String, i64, Vec<u8>)>| {
            v.sort();
            v
        };
        let at = |name: &str| r.0.join(".git").join(name);
        r.git(&["repack", "-adfq", "--depth=20", "--window=10"])?;
        // All of it.
        r.git(&["bundle", "create", "-q", ".git/all.bundle", "main"])?;
        let all = std::fs::read(at("all.bundle")).map_err(|e| e.to_string())?;
        let (things, outside, newest, wrong, _) = read(&all, &[])?;
        if !wrong.is_empty() || !outside.is_empty() || newest != states[how_many - 1] {
            return Err(format!("history {}: {:?}, outside {:?}, newest {} and not {}", n, wrong, outside, newest, states[how_many - 1]));
        }
        let want = sorted(r.things(&["main"])?);
        if sorted(things.clone()) != want {
            return Err(format!("history {}: {} things read, {} in git", n, things.len(), want.len()));
        }
        counts[1] += want.len();
        let odd = items(&ask("written_again", vec![bytes(&all)])?);
        if !odd.is_empty() {
            return Err(format!("history {}: {} lists and states aren't the same written again, {} the first", n, odd.len(), odd[0].text()));
        }
        // What came after one of them, told by git as different from what was there.
        let k = d.below(how_many as u64 - 1) as usize;
        r.git(&["branch", "-f", "older", &states[k]])?;
        r.git(&["bundle", "create", "-q", ".git/older.bundle", "older"])?;
        r.git(&["bundle", "create", "-q", ".git/since.bundle", "older..main"])?;
        let (older, since) = (std::fs::read(at("older.bundle")).map_err(|e| e.to_string())?, std::fs::read(at("since.bundle")).map_err(|e| e.to_string())?);
        let (things, outside, newest, wrong, _) = read(&since, &older)?;
        let want = sorted(r.things(&["main", "^older"])?);
        if !wrong.is_empty() || outside != [states[k].clone()] || newest != states[how_many - 1] || sorted(things.clone()) != want {
            return Err(format!("history {} since state {}: {:?}, outside {:?}, {} things and {} in git", n, k, wrong, outside, things.len(), want.len()));
        }
        counts[1] += want.len();
        // (With nothing known, only what's told whole.)
        let (fewer, ..) = read(&since, &[])?;
        if !fewer.iter().all(|t| want.contains(t)) {
            return Err(format!("history {} since state {}: something that isn't in it", n, k));
        }
        counts[2] += want.len() - fewer.len();
        // Written here: git takes it, whole and as what came after.
        let (written, after) = (taken(&ask("read_and_written", vec![bytes(&all)])?), taken(&ask("read_and_written", vec![bytes(&older)])?));
        let _ = std::fs::write(at("written.bundle"), &written);
        let _ = std::fs::write(at("after.bundle"), &after);
        let to = Repo::new(&format!("t{}", n))?;
        let from = |name: &str| at(name).to_string_lossy().into_owned();
        to.git(&["fetch", "-q", &from("after.bundle"), "main:one"])?;
        to.git(&["fetch", "-q", &from("since.bundle"), "main:two"])?;
        to.git(&["fetch", "-q", &from("written.bundle"), "main:three"])?;
        to.git(&["fsck", "--strict", "--full"])?;
        let (two, three) = (to.said(&["rev-parse", "two"])?, to.said(&["rev-parse", "three"])?);
        if two != newest || three != newest || sorted(to.things(&["three"])?) != sorted(r.things(&["main"])?) {
            return Err(format!("history {}: git reads something else from the bundle written here", n));
        }
        // Damaged: refused, or the same things under the same names.
        for _ in 0..12 {
            let mut b = if d.below(2) == 0 { all.clone() } else { since.clone() };
            match d.below(3) {
                0 => b.truncate(d.below(b.len() as u64) as usize),
                _ => {
                    for _ in 0..1 + d.below(3) {
                        let k = d.below(b.len() as u64) as usize;
                        b[k] ^= 1 << d.below(8);
                    }
                }
            }
            let (things, _, _, wrong, _) = read(&b, &older)?;
            let all = r.things(&["main"])?;
            if wrong.is_empty() && !things.iter().all(|t| all.contains(t)) {
                return Err(format!("history {}: a damaged bundle taken for a good one", n));
            }
            counts[3] += 1;
        }
        let mut two = [0; 2];
        inside(&r, &mut d, &all, &mut two, if n == 0 { 120 } else { 12 }).map_err(|e| format!("history {}: {}", n, e))?;
        (counts[4], counts[5]) = (counts[4] + two[0], counts[5] + two[1]);
        counts[0] += how_many;
    }
    Ok(counts)
}

// ---- the door -----------------------------------------------------------------------------------

/// A computer with Theos, as its Terminal sees it: what Theos says it was built from and the
/// sources it carries, the folder Theos source, and what's kept there of the history.
#[derive(Clone)]
struct Computer {
    base: String,
    carried: Vec<(String, String)>,
    folder: BTreeMap<String, String>,
    store: Vec<u8>,
    fresh: bool,
    clock: u64,
    zone: &'static str,
}

const WAYS: [&str; 4] = ["src/parts", "src/pdf", "src/media", "apps/docs/src"];

impl Computer {
    /// One with the Theos that's built from what the repository has now.
    fn built(r: &Repo, clock: u64, zone: &'static str) -> Result<Computer, String> {
        let mut c = Computer { base: String::new(), carried: Vec::new(), folder: BTreeMap::new(), store: Vec::new(), fresh: false, clock, zone };
        c.updated(r)?;
        c.fetch();
        Ok(c)
    }

    /// Theos itself a newer one: what's in the folder stays.
    fn updated(&mut self, r: &Repo) -> Result<(), String> {
        let mut files = Vec::new();
        for way in WAYS {
            let mut here: Vec<String> = std::fs::read_dir(r.0.join(way)).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".bravo")).collect()).unwrap_or_default();
            here.sort();
            files.extend(here.into_iter().map(|n| (String::from(n.trim_end_matches(".bravo")), format!("{}/{}", way, n))));
        }
        self.base = historybase::base(&r.0, &files).ok_or("git doesn't say what the base is")?;
        self.carried = files.iter().map(|f| (f.0.clone(), std::fs::read_to_string(r.0.join(&f.1)).unwrap_or_default())).collect();
        self.fresh = false;
        Ok(())
    }

    /// `build sources`, where nothing of the person's own is in the way.
    fn fetch(&mut self) {
        self.folder.extend(self.carried.iter().cloned());
        self.fresh = true;
    }

    /// The Terminal's `history`: the lines it says, or why not; and what's to be written, written.
    fn history(&mut self, what: &str, words: &[&str], file: &[u8]) -> Result<Result<Vec<String>, String>, String> {
        self.clock += 61;
        let base = format!("now {} {}\n{}", self.clock, self.zone, self.base);
        let names = |l: &[(String, String)], k: usize| texts(&l.iter().map(|f| if k == 0 { f.0.as_str() } else { f.1.as_str() }).collect::<Vec<_>>());
        let folder: Vec<(String, String)> = self.folder.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        let args = vec![Value::Text(Counted::new(base)), names(&self.carried, 0), names(&self.carried, 1), bytes(&self.store), names(&folder, 0), names(&folder, 1), Value::Truth(self.fresh), Value::Text(Counted::new(String::from(what))), texts(words), bytes(file)];
        let v = run_with("history", "history", args, &mut Quiet)?;
        let wrong = v.field(1).map_or("", |t| t.text());
        if !wrong.is_empty() {
            if v.field(2).map(taken).is_some_and(|s| !s.is_empty()) || !lines_of(v.field(3)).is_empty() || !lines_of(v.field(5)).is_empty() {
                return Err(format!("history {}: refused ({}), and something's to be written all the same", what, wrong));
            }
            return Ok(Err(String::from(wrong)));
        }
        let store = v.field(2).map(taken).unwrap_or_default();
        if !store.is_empty() {
            self.store = store;
        }
        for (name, text) in lines_of(v.field(3)).into_iter().zip(lines_of(v.field(4))) {
            self.folder.insert(name, text);
        }
        for name in lines_of(v.field(5)) {
            if self.folder.remove(&name).is_none() {
                return Err(format!("history {}: {} is to go from the folder, and isn't in it", what, name));
            }
        }
        if matches!(v.field(6), Some(Value::Truth(true))) {
            self.fresh = true;
        }
        Ok(Ok(lines_of(v.field(0))))
    }

    /// The person at it: some lines changed in some files, a new file, one of their own gone.
    fn edited(&mut self, d: &mut Dice) {
        for _ in 0..1 + d.below(3) {
            let names: Vec<String> = self.folder.keys().cloned().collect();
            let own: Vec<&String> = names.iter().filter(|n| !self.carried.iter().any(|c| c.0 == **n)).collect();
            match d.below(12) {
                0 => {
                    let l: Vec<String> = some_lines(d, 30, 1_000_000_000);
                    self.folder.insert(format!("new{}", d.below(5)), l.join("\n") + "\n");
                }
                1 if !own.is_empty() => {
                    self.folder.remove(*d.pick(&own));
                }
                _ => {
                    let name = d.pick(&names).clone();
                    self.folder.insert(name.clone(), a_few_lines(&self.folder[&name], d));
                }
            }
        }
    }
}

/// A few lines of a text changed, in one place or two.
fn a_few_lines(text: &str, d: &mut Dice) -> String {
    let l: Vec<String> = text.split('\n').map(String::from).collect();
    let times = 1 + d.below(2);
    changed(&l, d, 1_000_000_000, times).join("\n")
}

/// A repository like Theos's own, some of its files nothing to do with Bravo.
fn theos_like(name: &str, d: &mut Dice) -> Result<Repo, String> {
    let r = Repo::new(name)?;
    // (Short ones while what's asked is noted, for questions that Theos can carry.)
    let most = if std::env::var_os("QUESTIONS").is_some() { 9 } else { 60 };
    for f in ["src/parts/menuui.bravo", "src/parts/dates.bravo", "src/parts/keys.bravo", "src/pdf/pdf.bravo", "src/pdf/unpack.bravo", "src/media/media.bravo", "apps/docs/src/pdfui.bravo", "src/parts.rs", "src/parts/questions/keys.out", "apps/docs/src/terminal.rs", "apps/docs/Cargo.toml", "tools/share.py", "STATUS.md"] {
        r.write(f, (some_lines(d, most, 1_000_000_000).join("\n") + "\n").as_bytes());
    }
    r.commit("The first", 1_798_000_000, "-0500")?;
    for k in 0..2 {
        others(&r, d, 2);
        r.commit(&format!("And more {}", k), 1_798_000_100 + k, "-0500")?;
    }
    Ok(r)
}

/// Somebody at the repository: files of any kind changed.
fn others(r: &Repo, d: &mut Dice, times: u64) {
    for _ in 0..times {
        let f = *d.pick(&["src/parts/menuui.bravo", "src/parts/dates.bravo", "src/parts/keys.bravo", "src/pdf/pdf.bravo", "apps/docs/src/pdfui.bravo", "src/parts.rs", "apps/docs/src/terminal.rs", "tools/share.py", "STATUS.md", "src/parts/fresh.bravo"]);
        let was = std::fs::read_to_string(r.0.join(f)).unwrap_or_default();
        r.write(f, a_few_lines(&was, d).as_bytes());
    }
}

/// What a computer's history says, held to git: git takes it in, finds nothing wrong with it, and
/// its newest state has the folder's files (`saved`: nothing is in the folder that isn't saved).
/// Each state put together from two is what git puts together from them.
fn held_to_git(r: &Repo, c: &Computer, saved: bool, seen: &mut BTreeSet<String>, counts: &mut [usize; 8]) -> Result<String, String> {
    if c.store.is_empty() {
        return Ok(String::new());
    }
    r.write(".git/theirs.bundle", &c.store);
    r.git(&["fetch", "-q", ".git/theirs.bundle", "+main:theirs"])?;
    let tip = r.said(&["rev-parse", "theirs"])?;
    r.git(&["fsck", "--strict", "--connectivity-only"])?;
    if saved {
        let mut want = BTreeMap::new();
        for way in WAYS {
            for line in String::from_utf8_lossy(&r.git(&["ls-tree", "-z", &format!("theirs:{}", way)]).unwrap_or_default()).split('\0') {
                if let Some(name) = line.split('\t').nth(1).and_then(|n| n.strip_suffix(".bravo")) {
                    want.insert(String::from(name), String::from_utf8_lossy(&r.git(&["show", &format!("theirs:{}/{}.bravo", way, name)])?).into_owned());
                }
            }
        }
        if want != c.folder {
            let odd: Vec<&String> = want.keys().chain(c.folder.keys()).filter(|k| want.get(*k) != c.folder.get(*k)).collect();
            return Err(format!("the newest state's files aren't the folder's: {:?}", odd));
        }
    }
    for line in r.said(&["log", "--format=%H %P", "theirs"])?.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        if w.len() != 3 || !seen.insert(String::from(w[0])) || !r.said(&["log", "-1", "--format=%an", w[0]])?.starts_with("Theos") {
            continue;
        }
        let words = r.said(&["log", "-1", "--format=%s", w[0]])?;
        if !words.contains("put together") {
            continue;
        }
        let out = r.command(&["merge-tree", "--write-tree", "-X", "no-renames", w[1], w[2]]).output().map_err(|e| e.to_string())?;
        let tree = r.said(&["rev-parse", &format!("{}^{{tree}}", w[0])])?;
        let bases: Vec<String> = r.said(&["merge-base", "--all", w[1], w[2]])?.lines().map(String::from).collect();
        match out.status.code() {
            Some(0) if String::from_utf8_lossy(&out.stdout).trim() == tree => counts[2] += 1,
            // (Two that have several newest states before them both: git puts those together first;
            // here it's one of them.)
            _ if bases.len() > 1 => {
                let mut any = false;
                for b in &bases {
                    let out = r.command(&["merge-tree", "--write-tree", "-X", "no-renames", &format!("--merge-base={}", b), w[1], w[2]]).output().map_err(|e| e.to_string())?;
                    any |= out.status.code() == Some(1) || String::from_utf8_lossy(&out.stdout).trim() == tree;
                }
                if !any {
                    return Err(format!("{} and {} put together as {}, and git makes that from none of {:?}", w[1], w[2], tree, bases));
                }
                counts[3] += 1;
            }
            Some(0) => return Err(format!("{} and {} put together as {}, and git makes {}", w[1], w[2], tree, String::from_utf8_lossy(&out.stdout).trim())),
            _ => counts[3] += 1,
        }
    }
    Ok(tip)
}

/// Two computers with Theos and the repository, each changing the same sources, and what's
/// changed carried between them every way.
fn computers(rounds: usize) -> Result<[usize; 8], String> {
    let mut d = Dice(0xca_44_1e_d);
    let mut n = [0; 8];
    for round in 0..rounds {
        let r = theos_like(&format!("c{}", round), &mut d)?;
        let mut clock = 1_798_100_000u64;
        let mut c = [Computer::built(&r, clock, "-0500")?, Computer::built(&r, clock, "+0530")?];
        let mut seen = BTreeSet::new();
        let mut did = Vec::new();
        for _ in 0..14 {
            clock += 5000;
            let k = d.below(2) as usize;
            c[k].clock = clock;
            let what = *d.pick(&["save", "save", "save", "other", "other", "back", "repository", "pull", "pull", "theos", "look"]);
            did.push(format!("{} {}", k, what));
            let at = |why: String| format!("round {}, {}: {}", round, did.join(", "), why);
            if what == "save" || d.below(3) > 0 {
                c[k].edited(&mut d);
            }
            let was = c[k].clone();
            let mut saved = true;
            let said = match what {
                "save" => {
                    n[0] += 1;
                    c[k].history("save", &["what", "was", &format!("changed: {}", d.below(1000))], &[])
                }
                // The other computer's history, by stick.
                "other" => {
                    let store = c[1 - k].store.clone();
                    if store.is_empty() {
                        continue;
                    }
                    n[1] += 1;
                    c[k].history("take", &[], &store)
                }
                "back" => {
                    saved = false;
                    let said = c[k].history("back", &[&format!("{}", 1 + d.below(4))], &[]);
                    if let Ok(Ok(_)) = said {
                        n[6] += 1;
                    }
                    said
                }
                // Changed where the repository is, with or without what was made on Theos.
                "repository" => {
                    if d.below(2) == 0 && !c[k].store.is_empty() {
                        held_to_git(&r, &c[k], false, &mut seen, &mut n).map_err(&at)?;
                        r.git(&["reset", "-q", "--hard"])?;
                        let when = format!("{} -0500", clock);
                        let out = r.command(&["merge", "-q", "--no-edit", "-X", "ours", "-X", "no-renames", "theirs"]).env("GIT_AUTHOR_DATE", &when).env("GIT_COMMITTER_DATE", &when).output().map_err(|e| e.to_string())?;
                        if !out.status.success() {
                            r.git(&["merge", "--abort"])?;
                        }
                    }
                    others(&r, &mut d, 2);
                    r.commit("Changed in the repository", clock, "-0500")?;
                    continue;
                }
                "pull" => {
                    let from = c[k].base.lines().next().and_then(|l| l.strip_prefix("commit ")).map(String::from).ok_or("no base")?;
                    if r.said(&["rev-parse", "main"])? == from {
                        continue;
                    }
                    r.git(&["bundle", "create", "-q", ".git/repo.bundle", &format!("{}..main", from)])?;
                    let file = std::fs::read(r.0.join(".git/repo.bundle")).map_err(|e| e.to_string())?;
                    n[4] += 1;
                    c[k].history("take", &[], &file)
                }
                // A newer Theos on the same computer.
                "theos" => {
                    c[k].updated(&r)?;
                    if c[k].store.is_empty() {
                        c[k].folder.clear();
                        c[k].fetch();
                        continue;
                    }
                    n[5] += 1;
                    let said = c[k].history("update", &[], &[]);
                    saved = !matches!(&said, Ok(Ok(l)) if l.iter().any(|l| l.ends_with("already")));
                    said
                }
                _ => {
                    saved = false;
                    let said = c[k].history("", &[], &[]);
                    if let Ok(Ok(l)) = &said {
                        listed_as_git(&r, &c[k], l).map_err(&at)?;
                    }
                    if c[k].store != was.store || c[k].folder != was.folder {
                        return Err(at(String::from("looking changed something")));
                    }
                    said
                }
            }
            .map_err(&at)?;
            match said {
                Err(why) => {
                    if c[k].store != was.store || (what != "save" && what != "theos" && c[k].folder != was.folder) {
                        return Err(at(format!("refused ({}), and something changed", why)));
                    }
                    let usual = ["goes on from a Theos that this one doesn't know", "isn't one of the sources Theos carries", "back to which state", "`build sources` first"];
                    if !usual.iter().any(|u| why.contains(u)) {
                        return Err(at(why));
                    }
                    n[7] += 1;
                    // (A Theos whose newer sources can't be put with what's here: that computer begins anew.)
                    if what == "theos" {
                        c[k] = Computer::built(&r, clock, c[k].zone)?;
                    }
                }
                Ok(_) => {
                    held_to_git(&r, &c[k], saved, &mut seen, &mut n).map_err(&at)?;
                    // Nothing that was in the folder is lost: it's the folder still, or in a state.
                    if what != "look" && c[k].store != was.store {
                        kept_somewhere(&r, &was).map_err(&at)?;
                    }
                    // Lines that clash are settled: one of the two, or both.
                    for text in c[k].folder.values_mut() {
                        if text.lines().any(|l| l.starts_with("<<<<<<< ")) {
                            *text = text.split('\n').filter(|l| !l.starts_with("<<<<<<< ") && !l.starts_with(">>>>>>> ") && *l != "=======").collect::<Vec<_>>().join("\n");
                        }
                    }
                }
            }
        }
    }
    Ok(n)
}

/// Every file that was in a folder is in some state that git has now.
fn kept_somewhere(r: &Repo, was: &Computer) -> Result<(), String> {
    let mut list = String::new();
    for (k, text) in was.folder.values().enumerate() {
        r.write(&format!(".git/kept/{}", k), text.as_bytes());
        list.push_str(&format!(".git/kept/{}\n", k));
    }
    let ids = r.git_told(&["hash-object", "--no-filters", "--stdin-paths"], list.as_bytes())?;
    let there = r.git_told(&["cat-file", "--batch-check"], &ids)?;
    let there = String::from_utf8_lossy(&there).into_owned();
    match there.lines().zip(was.folder.keys()).find(|(l, _)| l.ends_with("missing")) {
        Some((_, name)) => Err(format!("what was in {} is in no state", name)),
        None => Ok(()),
    }
}

/// The states `history` lists are git's, in an order git could give, with their times and words.
fn listed_as_git(r: &Repo, c: &Computer, lines: &[String]) -> Result<(), String> {
    if c.store.is_empty() {
        return Ok(());
    }
    r.write(".git/theirs.bundle", &c.store);
    r.git(&["fetch", "-q", ".git/theirs.bundle", "+main:theirs"])?;
    let git = r.git_told(&["log", "--format=%ad  %s", "--date=format:%-d %b %Y %H:%M", "theirs"], &[])?;
    let git: Vec<String> = String::from_utf8_lossy(&git).lines().map(String::from).collect();
    let mut next = 1;
    for l in lines {
        let Some(rest) = l.strip_prefix(&format!("{}  ", next)) else { continue };
        let rest = rest.strip_suffix(" (Somebody Else)").unwrap_or(rest);
        if !git.iter().any(|g| g == rest) || (next == 1 && rest != git[0]) {
            return Err(format!("{:?} is listed, and git has {:?}", rest, git));
        }
        next += 1;
    }
    if next == 1 {
        return Err(format!("no state is listed: {:?}", lines));
    }
    Ok(())
}

/// A fixed story on two computers and a repository, with every line the Terminal would say held
/// to what's kept in `tests/history/said.txt` (read through by a person when it was written down;
/// `HISTORY_BLESS=1` writes it anew), and the times said held to git's.
fn sentences() -> Result<usize, String> {
    let r = Repo::new("said")?;
    let file = |name: &str, n: usize| (1..=n).map(|k| format!("{} {}\n", name, k)).collect::<String>();
    for (way, name, n) in [("src/parts", "menuui", 20), ("src/parts", "dates", 6), ("src/parts", "keys", 3), ("src/pdf", "unpack", 2), ("src/media", "media", 2), ("apps/docs/src", "pdfui", 2)] {
        r.write(&format!("{}/{}.bravo", way, name), file(name, n).as_bytes());
    }
    r.write("src/parts.rs", b"// not Bravo\n");
    r.commit("The first", 1_798_000_000, "-0500")?;
    let mut out = String::new();
    // One thing asked, its answer put with the rest.
    fn asked(out: &mut String, who: &str, c: &mut Computer, what: &str, words: &str, file: &[u8]) -> Result<(), String> {
        let was = (c.folder.clone(), c.store.clone());
        let said = c.history(what, &words.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>(), file)?;
        out.push_str(&format!("{}> history {}\n", who, [what, words].iter().filter(|w| !w.is_empty()).copied().collect::<Vec<_>>().join(" ")));
        match said {
            Ok(lines) => lines.iter().for_each(|l| out.push_str(&format!("{}\n", l))),
            Err(why) => out.push_str(&format!("REFUSED: {}\n", why)),
        }
        for (name, text) in &c.folder {
            if was.0.get(name) != Some(text) {
                out.push_str(&format!("[{} written, {} lines]\n", name, text.lines().count()));
            }
        }
        was.0.keys().filter(|n| !c.folder.contains_key(*n)).for_each(|n| out.push_str(&format!("[{} gone]\n", n)));
        out.push_str(if c.store == was.1 { "" } else { "[the history kept]\n" });
        Ok(())
    }
    let change = |c: &mut Computer, name: &str, from: &str, to: &str| {
        if let Some(t) = c.folder.get_mut(name) {
            *t = t.replacen(from, to, 1);
        }
    };
    let bundle = |which: &str| -> Result<Vec<u8>, String> {
        r.git(&["bundle", "create", "-q", ".git/repo.bundle", which])?;
        std::fs::read(r.0.join(".git/repo.bundle")).map_err(|e| e.to_string())
    };
    let mut a = Computer::built(&r, 1_798_100_000, "-0500")?;
    let mut b = Computer::built(&r, 1_798_200_000, "+0530")?;
    let first = r.said(&["rev-parse", "main"])?;

    // Nothing kept yet.
    let mut older = a.clone();
    older.fresh = false;
    asked(&mut out, "older", &mut older, "", "", &[])?;
    asked(&mut out, "older", &mut older, "save", "what I changed", &[])?;
    let mut nowhere = a.clone();
    nowhere.base = String::new();
    asked(&mut out, "nowhere", &mut nowhere, "", "", &[])?;
    let mut broken = a.clone();
    broken.store = b"# v2 git bundle\nnothing of the kind".to_vec();
    asked(&mut out, "broken", &mut broken, "", "", &[])?;
    for (what, words) in [("", ""), ("changes", ""), ("changes", "1"), ("back", ""), ("back", "1"), ("update", ""), ("save", ""), ("save", "nothing yet"), ("nonsense", "")] {
        asked(&mut out, "a", &mut a, what, words, &[])?;
    }
    asked(&mut out, "a", &mut a, "take", "", b"this is no bundle")?;
    // Changed: lines in and out, a new file, one gone.
    change(&mut a, "menuui", "menuui 3\n", "menuui three\n");
    asked(&mut out, "a", &mut a, "", "", &[])?;
    asked(&mut out, "a", &mut a, "changes", "", &[])?;
    asked(&mut out, "a", &mut a, "changes", "menuui.bravo", &[])?;
    asked(&mut out, "a", &mut a, "changes", "dates", &[])?;
    asked(&mut out, "a", &mut a, "save", "a line of the menu", &[])?;
    asked(&mut out, "a", &mut a, "save", "the same again", &[])?;
    asked(&mut out, "a", &mut a, "", "", &[])?;
    change(&mut a, "menuui", "menuui 7\nmenuui 8\n", "");
    change(&mut a, "menuui", "menuui 19\n", "menuui 19\nmore\nand more\n");
    a.folder.insert(String::from("mine"), String::from("use machine\n"));
    a.folder.insert(String::from("other"), file("other", 4));
    asked(&mut out, "a", &mut a, "", "", &[])?;
    asked(&mut out, "a", &mut a, "changes", "", &[])?;
    asked(&mut out, "a", &mut a, "save", "two files of my own  ", &[])?;
    a.folder.remove("mine");
    change(&mut a, "pdfui", "pdfui 2\n", "pdfui 2");
    change(&mut a, "unpack", "unpack 1\n", "unpack one\n");
    change(&mut a, "media", "media 1\n", "media one\n");
    asked(&mut out, "a", &mut a, "changes", "", &[])?;
    asked(&mut out, "a", &mut a, "save", "one of them gone", &[])?;
    for words in ["1", "2", "3", "1 2", "2 1", "1 3 menuui", "3 1 menuui", "1 menuui", "4", "0", "1 4"] {
        asked(&mut out, "a", &mut a, "changes", words, &[])?;
    }
    asked(&mut out, "a", &mut a, "", "", &[])?;
    // Back: one file, a file that isn't there, everything, with something not saved.
    asked(&mut out, "a", &mut a, "back", "3 mine", &[])?;
    asked(&mut out, "a", &mut a, "back", "3 dates", &[])?;
    asked(&mut out, "a", &mut a, "back", "2 menuui", &[])?;
    asked(&mut out, "a", &mut a, "back", "3 menuui", &[])?;
    asked(&mut out, "a", &mut a, "back", "3", &[])?;
    asked(&mut out, "a", &mut a, "back", "9", &[])?;
    asked(&mut out, "a", &mut a, "", "", &[])?;
    asked(&mut out, "a", &mut a, "back", "2", &[])?;
    asked(&mut out, "a", &mut a, "back", "2", &[])?;
    asked(&mut out, "a", &mut a, "save", "and back again", &[])?;
    // To the other computer, which has changed things too: nothing in the way, then a clash.
    change(&mut b, "dates", "dates 5\n", "dates five\n");
    asked(&mut out, "b", &mut older, "take", "", &a.store.clone())?;
    asked(&mut out, "b", &mut b, "take", "", &a.store.clone())?;
    asked(&mut out, "b", &mut b, "take", "", &a.store.clone())?;
    change(&mut b, "dates", "dates 1\n", "dates one\n");
    asked(&mut out, "b", &mut b, "take", "", &a.store.clone())?;
    change(&mut b, "menuui", "menuui 12\n", "menuui twelve there\n");
    asked(&mut out, "b", &mut b, "save", "twelve", &[])?;
    change(&mut a, "menuui", "menuui 12\n", "menuui a dozen\n");
    asked(&mut out, "a", &mut a, "take", "", &b.store.clone())?;
    asked(&mut out, "a", &mut a, "changes", "1", &[])?;
    change(&mut a, "menuui", "<<<<<<< here\nmenuui a dozen\n=======\n", "");
    change(&mut a, "menuui", ">>>>>>> there\n", "");
    asked(&mut out, "a", &mut a, "save", "twelve it is", &[])?;
    asked(&mut out, "a", &mut a, "", "", &[])?;
    asked(&mut out, "b", &mut b, "take", "", &a.store.clone())?;
    asked(&mut out, "b", &mut b, "", "", &[])?;
    // From the repository, and into it: times of every kind, at the turns of years and leap days.
    let mut plain = Computer::built(&r, 1_798_300_000, "+0000")?;
    for (k, (seconds, zone)) in [(100_000_000u64, "+0000"), (951_782_399, "+0000"), (951_868_799, "+0000"), (951_868_800, "+0000"), (978_307_199, "+0000"), (1_798_761_599, "-0930"), (4_107_542_399, "+0000"), (4_107_542_400, "+0000"), (4_102_444_799, "+1400"), (4_133_980_800, "+0000")].into_iter().enumerate() {
        r.write("src/parts/keys.bravo", file("key", k + 1).as_bytes());
        r.write("src/parts.rs", format!("// {}\n", k).as_bytes());
        r.commit(&format!("At {}\n\nAnd more of it.", seconds), seconds, zone)?;
    }
    let all = bundle(&format!("{}..main", first))?;
    asked(&mut out, "plain", &mut plain, "take", "", &all)?;
    let said = plain.history("", &[], &[])??;
    listed_as_git(&r, &plain, &said)?;
    asked(&mut out, "plain", &mut plain, "", "", &[])?;
    change(&mut plain, "keys", "key 1\n", "key one\n");
    asked(&mut out, "plain", &mut plain, "changes", "", &[])?;
    asked(&mut out, "plain", &mut plain, "save", "after all those", &[])?;
    asked(&mut out, "plain", &mut plain, "changes", "1", &[])?;
    // (A bundle that goes on from what isn't here.)
    let late = bundle("main~2..main")?;
    asked(&mut out, "a", &mut a, "take", "", &late)?;
    asked(&mut out, "a", &mut a, "take", "", &all)?;
    asked(&mut out, "a", &mut a, "", "", &[])?;
    // A newer Theos, with what was changed here and without.
    r.write("src/parts/fresh.bravo", file("fresh", 2).as_bytes());
    r.git(&["rm", "-q", "--cached", "src/media/media.bravo"])?;
    let _ = std::fs::remove_file(r.0.join("src/media/media.bravo"));
    r.commit("A file more and a file less", 4_133_990_000, "+0000")?;
    let mut new = b.clone();
    new.updated(&r)?;
    asked(&mut out, "newer", &mut new, "", "", &[])?;
    change(&mut new, "dates", "dates 6\n", "dates six\n");
    asked(&mut out, "newer", &mut new, "update", "", &[])?;
    asked(&mut out, "newer", &mut new, "update", "", &[])?;
    asked(&mut out, "newer", &mut new, "", "", &[])?;
    asked(&mut out, "b", &mut b, "take", "", &new.store.clone())?;
    // More than is shown: lines, and states.
    let mut long = Computer::built(&r, 1_798_400_000, "+0000")?;
    long.folder.insert(String::from("long"), file("long", 450));
    asked(&mut out, "long", &mut long, "changes", "", &[])?;
    for k in 1..=31 {
        change(&mut long, "long", "long", "l");
        if k == 31 {
            asked(&mut out, "long", &mut long, "", "", &[])?;
        }
        long.history("save", &[&format!("number {}", k)], &[])??;
    }
    asked(&mut out, "long", &mut long, "", "", &[])?;
    asked(&mut out, "long", &mut long, "changes", "31", &[])?;

    let kept = crate::host_parts::home().join("tests/history/said.txt");
    if std::env::var_os("HISTORY_BLESS").is_some() {
        let _ = std::fs::create_dir_all(kept.parent().unwrap_or(Path::new("/")));
        std::fs::write(&kept, &out).map_err(|e| e.to_string())?;
    }
    let want = std::fs::read_to_string(&kept).unwrap_or_default();
    let (mut asking, mut lines) = ("", 0);
    for (k, (is, was)) in out.lines().chain(std::iter::repeat("(nothing more)")).zip(want.lines().chain(std::iter::once("(nothing more)"))).enumerate() {
        if is.contains("> history") {
            asking = is;
        }
        if is != was {
            return Err(format!("line {} of said.txt, in the answer to `{}`: said {:?}, and it was {:?}", k + 1, asking, is, was));
        }
        lines = k;
    }
    if out.lines().count() != want.lines().count() {
        return Err(format!("{} lines said, and there were {}", out.lines().count(), want.lines().count()));
    }
    Ok(lines)
}

/// `bravotest history theos`: Theos's own repository as it's committed (a copy of it that shares
/// its things, thrown away after): what each thing says there, and how long it takes.
pub fn on_theos() -> Result<(), String> {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let from = crate::host_parts::home().join("../..").canonicalize().map_err(|e| e.to_string())?;
    let r = Repo::new("theos")?;
    r.git(&["remote", "add", "origin", &from.to_string_lossy()])?;
    r.write(".git/objects/info/alternates", format!("{}\n", from.join(".git/objects").display()).as_bytes());
    r.git(&["fetch", "-q", "--no-tags", "origin", "HEAD:refs/heads/from"])?;
    r.git(&["symbolic-ref", "HEAD", "refs/heads/from"])?;
    r.git(&["checkout", "-q", "HEAD", "--", "src", "apps/docs"])?;
    let mut c = Computer::built(&r, 1_798_840_000, "-0500")?;
    println!("what Theos says it was built from: {} bytes, {} sources", c.base.len(), c.carried.len());
    let asked = |c: &mut Computer, what: &str, words: &[&str], file: &[u8]| -> Result<(), String> {
        let t = std::time::Instant::now();
        let said = c.history(what, words, file)?;
        println!("> history {} {}   ({} ms, {} KB kept)", what, words.join(" "), t.elapsed().as_millis(), c.store.len() / 1024);
        said.unwrap_or_else(|why| vec![format!("refused: {}", why)]).iter().for_each(|l| println!("{}", l));
        Ok(())
    };
    asked(&mut c, "", &[], &[])?;
    let mut other = c.clone();
    let text = c.folder.get_mut("menuui").ok_or("there's no menuui")?;
    *text = text.replacen("\n\n", "\n-- (A line put in.)\n\n", 2);
    asked(&mut c, "changes", &[], &[])?;
    asked(&mut c, "save", &["the", "menu", "says", "more"], &[])?;
    asked(&mut c, "", &[], &[])?;
    c.folder.insert(String::from("mine"), String::from("use machine\n"));
    asked(&mut c, "save", &["a", "file", "of", "my", "own"], &[])?;
    let text = other.folder.get_mut("dates").ok_or("there's no dates")?;
    text.push_str("\n-- (And one at the end.)\n");
    asked(&mut other, "take", &[], &c.store.clone())?;
    asked(&mut other, "", &[], &[])?;
    asked(&mut other, "back", &["4"], &[])?;
    asked(&mut other, "", &[], &[])?;
    r.write(".git/theirs.bundle", &other.store);
    r.git(&["fetch", "-q", ".git/theirs.bundle", "+main:theirs"])?;
    println!("{}", r.said(&["log", "--graph", "--stat", "--format=%h %an %ad %s", "from..theirs"])?);
    Ok(())
}

/// `bravotest history [pack|git|...]`, and a part of the whole run.
pub fn exact(score: &mut Score, only: &str) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = crate::host_parts::home().join("../../src/parts");
    for p in ["unpacking", "packing", "history_store", "history_lines", "history"] {
        crate::six::part(score, &folder, p);
    }
    given("history_pieces", PIECES, &std::env::var_os("BRAVO_PARTS").map_or(folder, PathBuf::from));
    let rounds = |name: &str, usual: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    if only.is_empty() || only == "pack" {
        let done = packing(rounds("PACK_ROUNDS", 120));
        let (pieces, total) = *done.as_ref().unwrap_or(&(0, 0));
        score.check(&format!("history: packed to the bytes the Rust packs them to, and unpacked again from among others ({} pieces, {} bytes)", pieces, total), done.is_ok(), || done.clone().err().unwrap_or_default());
    }
    if only.is_empty() || only == "lines" {
        let done = differences(rounds("HISTORY_ROUNDS", 600));
        let c = *done.as_ref().unwrap_or(&(0, 0));
        score.check(&format!("history: what's different between two texts is right, the least there can be, and put low ({} pairs, {} changes)", c.0, c.1), done.is_ok(), || done.clone().err().unwrap_or_default());
        let done = merges(rounds("HISTORY_ROUNDS", 600));
        let c = *done.as_ref().unwrap_or(&[0; 5]);
        score.check(&format!("history: two people's changes are put together as git does it ({} merges: {} the same text, {} clash in both, {} in one only, {} in another order)", c[0], c[1], c[2], c[3], c[4]), done.is_ok(), || done.clone().err().unwrap_or_default());
    }
    if only.is_empty() || only == "door" || only == "said" {
        let done = sentences();
        score.check(&format!("history: a story of two computers and a repository, every word as it was read through ({} lines), and the times git's", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
    }
    if only.is_empty() || only == "door" {
        let done = computers(rounds("HISTORY_ROUNDS", 12));
        let c = *done.as_ref().unwrap_or(&[0; 8]);
        score.check(&format!("history: two computers and a repository change the same sources, and git has nothing to say against what's kept ({} states saved, {} times taken from the other, {} from the repository, {} newer Theoses, {} times back; {} put together just as git does it, {} that clash or can be done in several ways; {} refused)", c[0], c[1], c[4], c[5], c[6], c[2], c[3], c[7]), done.is_ok(), || done.clone().err().unwrap_or_default());
    }
    if only.is_empty() || only == "git" {
        let done = named();
        score.check(&format!("history: things are called what git calls them ({} files)", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
        let done = bundles(rounds("HISTORY_ROUNDS", 12));
        let c = *done.as_ref().unwrap_or(&[0; 6]);
        score.check(&format!("history: git's bundles are read, and git reads those written here ({} states, {} things, {} of them told as different from one that isn't there, {} damaged bundles; with the sum put right, {} that git takes and so does this, and {} that neither does)", c[0], c[1], c[2], c[3], c[4], c[5]), done.is_ok(), || done.clone().err().unwrap_or_default());
    }
}
