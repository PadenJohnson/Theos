//! Theos's "People.txt" and the names of each person's own files as its kernel had them in
//! Rust (`src/people.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/people.bravo`) against.

pub const NO_PIN: u32 = 10_000;
pub const COLOURS: [u32; 10] = [0; 10];

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: u32,
    pub name: String,
    pub colour: u8,
    pub pin: u32,
}

/// Where a person's settings are kept.
pub fn settings_file(id: u32) -> String {
    if id <= 1 { String::from("Settings.txt") } else { format!("Settings-{}.txt", id) }
}

/// The files in the library that are each person's own (by their first person's names).
pub const OWN_FILES: [&str; 15] = [
    "Notes.txt", "Contacts.vcf", "Calendar.txt", "Favorites.txt", "Recent.txt", "Books.txt", "Videos.txt", "Playlists.txt", "Programs.txt",
    "Desktop picture.jpg", "Desktop picture.png", "Discoveries.txt", "Calculator as it was.txt", "Pinch.txt", "Pinch draft.txt",
];

/// Person `id`'s copy of one of `OWN_FILES` (anything else is everyone's, its name as it is).
pub fn own_file(name: &str, id: u32) -> String {
    if id <= 1 || !OWN_FILES.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        return String::from(name);
    }
    match name.rfind('.') {
        Some(k) => format!("{}-{}{}", &name[..k], id, &name[k..]),
        None => format!("{}-{}", name, id),
    }
}

/// The name a person's copy has for the first person ("Calendar-3.txt" -> "Calendar.txt"),
/// for Settings and the files in `OWN_FILES`; other names as they are.
pub fn base_name(name: &str) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(k) => (&name[..k], &name[k..]),
        None => (name, ""),
    };
    if let Some(d) = stem.rfind('-') {
        let digits = &stem[d + 1..];
        if !digits.is_empty() && digits.len() <= 4 && digits.bytes().all(|b| b.is_ascii_digit()) {
            let base = format!("{}{}", &stem[..d], ext);
            if base.eq_ignore_ascii_case("Settings.txt") || OWN_FILES.iter().any(|f| f.eq_ignore_ascii_case(&base)) {
                return base;
            }
        }
    }
    String::from(name)
}

/// Where a person's picture (a photo of theirs) is kept.
pub fn picture_file(id: u32) -> String {
    format!("People-{}.png", id)
}

/// Whether a file at the top of the library is People's own (People.txt, the pictures).
pub fn is_people_file(name: &str) -> bool {
    if name.eq_ignore_ascii_case("People.txt") {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.strip_prefix("people-").and_then(|r| r.strip_suffix(".png")).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}


#[derive(Clone, Default, Debug)]
pub struct People {
    pub list: Vec<Person>,
}

impl People {
    pub fn from_text(t: &str) -> People {
        let mut list: Vec<Person> = Vec::new();
        for line in t.lines() {
            let mut it = line.splitn(4, '|');
            let (Some(id), Some(colour), Some(pin), Some(name)) = (it.next(), it.next(), it.next(), it.next()) else { continue };
            let (Ok(id), Ok(colour), Ok(pin)) = (id.trim().parse::<u32>(), colour.trim().parse::<u8>(), pin.trim().parse::<u32>()) else { continue };
            let name: String = name.trim().chars().take(24).collect();
            if id == 0 || name.is_empty() || list.iter().any(|p| p.id == id) {
                continue;
            }
            list.push(Person { id, name, colour: colour % COLOURS.len() as u8, pin: if pin <= 9999 { pin } else { NO_PIN } });
        }
        People { list }
    }

    pub fn to_text(&self) -> String {
        self.list.iter().map(|p| format!("{}|{}|{}|{}\n", p.id, p.colour, p.pin, p.name.replace(['\n', '|'], " "))).collect()
    }

    /// The number for someone new (never one that was used: their old settings file may
    /// still be there).
    // (The kernel's had `-> u32` and `+ 1` on a u32, which stopped the kernel for a
    // People.txt with the greatest such number in it: the sum it meant.)
    pub fn next_id(&self, highest_used: u32) -> u64 {
        self.list.iter().map(|p| p.id).max().unwrap_or(1).max(highest_used) as u64 + 1
    }

}
