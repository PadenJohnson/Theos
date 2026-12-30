#!/usr/bin/env python3
"""A part's records as Rust: for each record named, a struct with the same fields in the same
order, `val()` (the record as the part takes it) and `of()` (one the part gave back).

    tools/partrecords.py src/parts/settingsui.bravo Rect Act Item ... > src/settingsfacts.rs

The Rust that hands a part a record hands its fields by place, not by name: written by hand,
one field out of order is a page that doesn't show. Made from the part's own text, the two
can't differ. (The head of the file made is in HEADS below, by the part's name.)"""
import re, sys

HEADS = {
    "filesui": '''//! What the Files window is drawn from, and what it's drawn with: the records of the
//! kernel's part `parts/filesui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `files.rs`), `Stroke` one thing drawn, `Hit` what a press landed on.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.
''',
    "dockui": '''//! What the taskbar is drawn from, and what it's drawn with: the records of the kernel's
//! part `parts/dockui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `desktop.rs`), `Thing` one thing in the taskbar and where it is, `Laid` where everything
//! is, `Stroke` one thing drawn.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.
''',
    "menuui": '''//! What the Applications menu is drawn from, and what it's drawn with: the records of the
//! kernel's part `parts/menuui.bravo`, as Rust. `Facts` is what's to be shown (gathered by
//! `desktop.rs`), `Laid` where everything is, `Stroke` one thing drawn.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.
''',
    "pdfui": '''//! What the PDF window's frame is drawn from, and what it's drawn with: the records of the
//! docs program's part `apps/docs/src/pdfui.bravo`, as Rust. `Shown` is what the window says
//! of itself (gathered by `pdfui.rs`), `Button` where one of its buttons is, `Stroke` one
//! thing drawn, `Outcome` what a press comes to; `Sheet` a page's size, `View` where the
//! window is among its pages, `Laid` where everything lies for a view, `Step` what a key
//! comes to; `Added` something added to a page, `Corners` the box round it, `Begun` what a
//! press on a page begins, `Typed` what a key types.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.
''',
    "settingsui": '''//! What the Settings window's pages are made from, and what they're made of: the records of
//! the kernel's part `parts/settingsui.bravo`, as Rust. `Facts` is everything the kernel knows
//! that a page shows (gathered by `settingsui.rs`), `Shown` what the window itself remembers,
//! `Item` one thing on a page, `Dropped` a list that's open.
//!
//! Made by `tools/partrecords.py` from the part's own records: change them there, and make
//! this again. Shared with `tools/bravotest`, which holds the part to the Rust it replaced.
''',
}

def kind(t):
    t = t.strip()
    if t == "whole": return ("i64", "Val::Whole({0})", "{0}.whole()")
    if t == "number": return ("f64", "Val::Number({0})", "{0}.number()")
    if t == "truth": return ("bool", "Val::Truth({0})", "{0}.truth()")
    if t == "text": return ("String", "Val::Text({0}.clone())", "{0}.text()")
    if t == "maybe text": return ("Option<String>", "{0}.as_ref().map_or(Val::Nothing, |t| Val::Text(t.clone()))", "match {0} {{ Val::Nothing => None, t => Some(t.text()) }}")
    if t == "list of byte": return ("Vec<u8>", "Val::Bytes({0}.clone())", "{0}.byte_list()")
    if t == "list of whole": return ("Vec<i64>", "Val::List({0}.iter().map(|n| Val::Whole(*n)).collect())", "{0}.wholes()")
    if t == "list of number": return ("Vec<f64>", "Val::List({0}.iter().map(|n| Val::Number(*n)).collect())", "{0}.items().iter().map(Val::number).collect()")
    if t == "list of truth": return ("Vec<bool>", "Val::List({0}.iter().map(|n| Val::Truth(*n)).collect())", "{0}.items().iter().map(Val::truth).collect()")
    if t == "list of text": return ("Vec<String>", "Val::List({0}.iter().map(|n| Val::Text(n.clone())).collect())", "{0}.texts()")
    m = re.fullmatch(r"list of ([A-Z]\w*)", t)
    if m: return (f"Vec<{m.group(1)}>", "Val::List({0}.iter().map(" + m.group(1) + "::val).collect())", "{0}.items().iter().map(" + m.group(1) + "::of).collect()")
    if re.fullmatch(r"[A-Z]\w*", t):
        # (A record of another file's, such as the settings' own in the Settings window's
        # part: kept as the part gave it, for whoever knows that record to read.)
        if t not in RECORDS: return ("Option<Val>", "{0}.clone().unwrap_or(Val::Nothing)", "Some({0}.clone())")
        return (t, "{0}.val()", t + "::of({0})")
    raise SystemExit(f"a field of a kind this doesn't know: {t}")

RECORDS = {}

def main():
    path, wanted = sys.argv[1], sys.argv[2:]
    records, name, said = {}, None, []
    for line in open(path):
        m = re.match(r"record (\w+)", line)
        if m:
            name = m.group(1); records[name] = {"fields": [], "said": said}; said = []
            continue
        if name is None:
            said = said + [line[3:].rstrip()] if line.startswith("-- ") else []
            continue
        if line.startswith("end"):
            name, said = None, []
            continue
        m = re.match(r"    (\w+): (.+)", line)
        if m: records[name]["fields"].append((m.group(1), m.group(2)))
    RECORDS.update(records)
    part = path.split("/")[-1].split(".")[0]
    out = [HEADS.get(part, f"//! The records of the kernel's part `parts/{part}.bravo`, as Rust (made by `tools/partrecords.py`).\n")]
    out.append("// (Both ways are made for every record; a tool or the kernel uses the ones it needs.)\n#![allow(dead_code)]\n")
    # (`Vec` only where a record wanted has a list in it.)
    lists = any(kind(t)[0].startswith("Vec<") for r in wanted if r in records for _, t in records[r]["fields"])
    out.append("use alloc::string::String;\nuse alloc::vec;\n" + ("use alloc::vec::Vec;\n" if lists else "") + "\nuse crate::parts::Val;\n")
    for r in wanted:
        if r not in records: raise SystemExit(f"the part has no record called {r}")
        fields = records[r]["fields"]
        out.append("".join(f"/// {l}\n" for l in records[r]["said"]) + "#[derive(Clone, Debug, Default, PartialEq)]\npub struct " + r + " {\n" + "".join(f"    pub {n}: {kind(t)[0]},\n" for n, t in fields) + "}\n")
        made = ", ".join(kind(t)[1].format("self." + n) for n, t in fields)
        read = ", ".join(f"{n}: " + kind(t)[2].format(f"v.field({k})") for k, (n, t) in enumerate(fields))
        out.append(f"impl {r} {{\n    /// As the part takes it.\n    pub fn val(&self) -> Val {{\n        Val::Record(String::from(\"{r}\"), vec![{made}])\n    }}\n\n    /// One the part gave back.\n    pub fn of(v: &Val) -> {r} {{\n        {r} {{ {read} }}\n    }}\n}}\n")
    print("\n".join(out), end="")

main()
