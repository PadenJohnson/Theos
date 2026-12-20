//! Theos's "Later.txt" list as its kernel read and wrote it in Rust (`src/later.rs`, until 20
//! December 2026), kept here to hold the Bravo part (`src/parts/later.bravo`) against.

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub from: String,
    pub size: u64,
    pub to: String,
    pub replaces: String,
}

/// The list's text: "path<TAB>size" lines (copied to the same path in Theos storage), or
/// "path<TAB>size<TAB>destination<TAB>what it replaces".
pub fn list_text(list: &[(String, u64)]) -> String {
    list.iter().map(|(p, s)| format!("{}\t{}\r\n", p, s)).collect()
}

pub fn items_text(list: &[Item]) -> String {
    list.iter()
        .map(|i| if i.to == i.from && i.replaces.is_empty() { format!("{}\t{}\r\n", i.from, i.size) } else { format!("{}\t{}\t{}\t{}\r\n", i.from, i.size, i.to, i.replaces) })
        .collect()
}

pub fn parse(text: &str) -> Vec<Item> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.trim_end_matches(['\r', '\n']).split('\t').collect();
            let from = String::from(*f.first()?);
            let size = f.get(1)?.trim().parse().ok()?;
            let to = f.get(2).filter(|t| !t.is_empty()).map(|t| String::from(*t)).unwrap_or_else(|| from.clone());
            let replaces = f.get(3).map(|t| String::from(*t)).unwrap_or_default();
            Some(Item { from, size, to, replaces })
        })
        .collect()
}


/// Whether a file's place is on the list already.
pub fn listed(list: &[Item], to: &str) -> bool {
    list.iter().any(|i| i.to.eq_ignore_ascii_case(to))
}
