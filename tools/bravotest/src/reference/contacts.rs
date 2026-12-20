//! Theos's contacts file (vCard) and birthdays as its kernel had them in Rust
//! (`src/contacts.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/contacts.bravo`) against.

const LONG_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Contact {
    pub name: String,
    pub mobile: String,
    pub home: String,
    pub email: String,
    pub address: String,
    pub birthday: Option<(u8, u8, u16)>,
    pub notes: String,
}

/// A birthday in words: "June 4", or "June 4, 1945 (turns 81 this year)".
pub fn birthday_text(b: (u8, u8, u16), today: (u16, u8, u8)) -> String {
    let (m, d, y) = b;
    let base = format!("{} {}", LONG_MONTHS[(m.clamp(1, 12) - 1) as usize], d);
    if y == 0 || y > today.0 {
        return base;
    }
    let had = (today.1, today.2) >= (m, d);
    let age = today.0 - y;
    if (today.1, today.2) == (m, d) {
        format!("{}, {} ({} today)", base, y, age)
    } else if had { format!("{}, {} ({} this year)", base, y, age) } else { format!("{}, {} (turns {} this year)", base, y, age) }
}

/// A birthday typed in: "June 4", "4 June 1945", "6/4/1945", "1945-06-04" (month first with
/// slashes, as in the US).
pub fn parse_birthday(s: &str, this_year: u16) -> Option<(u8, u8, u16)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let nums: Vec<u32> = s.split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect();
    let lower = s.to_ascii_lowercase();
    let month_word = LONG_MONTHS.iter().position(|m| lower.contains(&m[..3].to_ascii_lowercase())).map(|i| i as u32 + 1);
    let (m, d, y) = if let Some(m) = month_word {
        let d = *nums.iter().find(|&&n| (1..=31).contains(&n))?;
        let y = nums.iter().copied().find(|&n| n > 31).unwrap_or(0);
        (m, d, y)
    } else if s.contains('-') && nums.len() == 3 && nums[0] > 31 {
        (nums[1], nums[2], nums[0])
    } else if nums.len() >= 2 {
        (nums[0], nums[1], nums.get(2).copied().unwrap_or(0))
    } else {
        return None;
    };
    let y = if (1..100).contains(&y) { if y + 2000 > this_year as u32 { y + 1900 } else { y + 2000 } } else { y };
    ((1..=12).contains(&m) && (1..=31).contains(&d) && (y == 0 || (1850..=2200).contains(&y))).then_some((m as u8, d as u8, y as u16))
}

// ---- vCard ------------------------------------------------------------------------------

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace(',', "\\,").replace(';', "\\;")
}

/// Read a vCard file (versions 2.1, 3.0 and 4.0, as phones write them).
pub fn parse(text: &str) -> Vec<Contact> {
    // Unfold: a line starting with a space or tab continues the one before.
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.trim_end_matches('\r');
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&raw[1..]);
        } else {
            lines.push(String::from(raw));
        }
    }
    let mut out = Vec::new();
    let mut cur: Option<Contact> = None;
    let mut structured = String::new();
    for line in &lines {
        let Some((key, value)) = line.split_once(':') else { continue };
        let mut parts = key.split(';');
        let name = parts.next().unwrap_or("").to_ascii_uppercase();
        let name = String::from(name.rsplit('.').next().unwrap_or("")); // "item1.TEL" groups
        let params = key.to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" if value.eq_ignore_ascii_case("VCARD") => {
                cur = Some(Contact::default());
                structured.clear();
            }
            "END" if value.eq_ignore_ascii_case("VCARD") => {
                if let Some(mut c) = cur.take() {
                    if c.name.trim().is_empty() {
                        // N: family;given;middle;prefix;suffix
                        let n: Vec<String> = structured.split(';').map(unescape).collect();
                        c.name = [n.get(3), n.get(1), n.get(2), n.first()].iter().filter_map(|p| p.filter(|s| !s.is_empty()).cloned()).collect::<Vec<_>>().join(" ");
                    }
                    if !c.name.trim().is_empty() || !c.mobile.is_empty() || !c.email.is_empty() {
                        out.push(c);
                    }
                }
            }
            _ => {
                let Some(c) = cur.as_mut() else { continue };
                match name.as_str() {
                    "FN" => c.name = unescape(value),
                    "N" => structured = String::from(value),
                    "TEL" => {
                        let number = unescape(value);
                        let number = number.trim_start_matches("tel:").trim();
                        let home = params.contains("HOME") && !params.contains("CELL");
                        if home && c.home.is_empty() {
                            c.home = String::from(number);
                        } else if c.mobile.is_empty() {
                            c.mobile = String::from(number);
                        } else if c.home.is_empty() {
                            c.home = String::from(number);
                        }
                    }
                    "EMAIL" if c.email.is_empty() => c.email = unescape(value),
                    "ADR" if c.address.is_empty() => {
                        // post box;extended;street;city;region;postcode;country
                        let a: Vec<String> = value.split(';').map(unescape).collect();
                        c.address = a.iter().skip(2).filter(|s| !s.trim().is_empty()).cloned().collect::<Vec<_>>().join(", ");
                    }
                    "BDAY" => {
                        let v = value.trim();
                        c.birthday = if let Some(md) = v.strip_prefix("--") {
                            let d: String = md.chars().filter(|c| c.is_ascii_digit()).collect();
                            (d.len() >= 4).then(|| (d[0..2].parse().unwrap_or(1), d[2..4].parse().unwrap_or(1), 0))
                        } else {
                            let d: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
                            (d.len() >= 8).then(|| (d[4..6].parse().unwrap_or(1), d[6..8].parse().unwrap_or(1), d[0..4].parse().unwrap_or(0)))
                        };
                    }
                    "NOTE" => c.notes = unescape(value),
                    _ => {}
                }
            }
        }
    }
    out
}

pub fn to_vcard(list: &[Contact]) -> String {
    let mut s = String::new();
    for c in list {
        s += "BEGIN:VCARD\r\nVERSION:3.0\r\n";
        s += &format!("FN:{}\r\n", escape(&c.name));
        // N: the last word as the family name, the rest as given names.
        let words: Vec<&str> = c.name.split_whitespace().collect();
        let (given, family) = match words.split_last() {
            Some((last, rest)) if !rest.is_empty() => (rest.join(" "), String::from(*last)),
            _ => (c.name.clone(), String::new()),
        };
        s += &format!("N:{};{};;;\r\n", escape(&family), escape(&given));
        if !c.mobile.is_empty() {
            s += &format!("TEL;TYPE=CELL:{}\r\n", escape(&c.mobile));
        }
        if !c.home.is_empty() {
            s += &format!("TEL;TYPE=HOME:{}\r\n", escape(&c.home));
        }
        if !c.email.is_empty() {
            s += &format!("EMAIL:{}\r\n", escape(&c.email));
        }
        if !c.address.is_empty() {
            s += &format!("ADR;TYPE=HOME:;;{};;;;\r\n", escape(&c.address));
        }
        if let Some((m, d, y)) = c.birthday {
            s += &if y > 0 { format!("BDAY:{:04}-{:02}-{:02}\r\n", y, m, d) } else { format!("BDAY:--{:02}{:02}\r\n", m, d) };
        }
        if !c.notes.is_empty() {
            s += &format!("NOTE:{}\r\n", escape(&c.notes));
        }
        s += "END:VCARD\r\n";
    }
    s
}

