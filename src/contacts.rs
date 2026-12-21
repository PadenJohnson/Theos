//! Contacts, as the desktop reads them: the address book ("Contacts.vcf", each person's own,
//! a vCard file), for the Applications menu's search, which opens Contacts at a person it
//! finds, and for the birthdays the Calendar and the desktop show. The Contacts app itself
//! is written in Bravo (`apps/bravo/contacts_app.bravo`); both read and write the file with
//! the kernel's part in Bravo, `parts/contacts.bravo`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::parts::Val;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Contact {
    pub name: String,
    pub mobile: String,
    pub home: String,
    pub email: String,
    pub address: String,
    /// (month, day, year or 0).
    pub birthday: Option<(u8, u8, u16)>,
    pub notes: String,
}

// The contacts' file (a vCard file) and birthdays in words and as typed in are the kernel's
// part in Bravo `parts/contacts.bravo`, which the Contacts app uses too.

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("contacts", function, args)
}

fn contact_val(c: &Contact) -> Val {
    let (born, (m, d, y)) = match c.birthday {
        Some(b) => (true, b),
        None => (false, (0, 0, 0)),
    };
    let t = |s: &str| Val::Text(String::from(s));
    Val::Record(
        String::from("Contact"),
        alloc::vec![t(&c.name), t(&c.mobile), t(&c.home), t(&c.email), t(&c.address), Val::Truth(born), Val::Whole(m as i64), Val::Whole(d as i64), Val::Whole(y as i64), t(&c.notes)],
    )
}

fn contact_of(v: &Val) -> Contact {
    Contact {
        name: v.field(0).text(),
        mobile: v.field(1).text(),
        home: v.field(2).text(),
        email: v.field(3).text(),
        address: v.field(4).text(),
        birthday: v.field(5).truth().then(|| (v.field(6).whole() as u8, v.field(7).whole() as u8, v.field(8).whole() as u16)),
        notes: v.field(9).text(),
    }
}

/// A birthday in words: "June 4", or "June 4, 1945 (turns 81 this year)".
pub fn birthday_text(b: (u8, u8, u16), today: (u16, u8, u8)) -> String {
    let w = |n: i64| Val::Whole(n);
    ask("birthday_text", alloc::vec![w(b.0 as i64), w(b.1 as i64), w(b.2 as i64), w(today.0 as i64), w(today.1 as i64), w(today.2 as i64)]).map(|v| v.text()).unwrap_or_default()
}

/// A birthday typed in: "June 4", "4 June 1945", "6/4/1945", "1945-06-04" (month first with
/// slashes, as in the US).
pub fn parse_birthday(s: &str) -> Option<(u8, u8, u16)> {
    let v = ask("read_birthday", alloc::vec![Val::Text(String::from(s)), Val::Whole(crate::rtc::date().0 as i64)])?;
    match v {
        Val::Nothing => None,
        v => Some((v.field(0).whole() as u8, v.field(1).whole() as u8, v.field(2).whole() as u16)),
    }
}

/// Read a vCard file (versions 2.1, 3.0 and 4.0, as phones write them; None: it couldn't be
/// read, so it mustn't be written over).
pub fn parse(text: &str) -> Option<Vec<Contact>> {
    ask("read_vcard", alloc::vec![Val::Text(String::from(text))]).map(|v| v.items().iter().map(contact_of).collect())
}

/// The contacts as a vCard file (None: it couldn't be made, so it mustn't be saved).
pub fn to_vcard(list: &[Contact]) -> Option<String> {
    let t = ask("vcard", alloc::vec![Val::List(list.iter().map(contact_val).collect())]);
    if t.is_none() {
        kprintln!("contacts: the vCard file couldn't be made, so it isn't saved");
    }
    t.map(|v| v.text())
}


/// The people, in Contacts' order (by name, A to Z).
pub struct ContactsApp {
    pub list: Vec<Contact>,
    loaded: bool,
}

impl ContactsApp {
    pub fn new() -> ContactsApp {
        ContactsApp { list: Vec::new(), loaded: false }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Contacts.vcf read (nothing, or one that couldn't be read: no one).
    pub fn load(&mut self, text: Option<&str>) {
        self.list = match text.map(parse) {
            Some(Some(list)) => list,
            Some(None) => {
                kprintln!("contacts: Contacts.vcf couldn't be read");
                Vec::new()
            }
            None => Vec::new(),
        };
        // (As Contacts lists them, so a person the search finds is opened by their place.)
        self.list.sort_by_key(|c| c.name.to_ascii_lowercase());
        self.loaded = true;
    }

    /// Everyone's birthday: (month, day, name).
    pub fn birthdays(&self) -> Vec<(u8, u8, String)> {
        self.list.iter().filter_map(|c| c.birthday.map(|(m, d, _)| (m, d, c.name.clone()))).collect()
    }
}
