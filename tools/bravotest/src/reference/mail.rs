//! What an email message says about itself, as Theos's Mail app read it in Rust
//! (`apps/tools/src/mail.rs`, until 20 December 2026), kept here to hold the Bravo part
//! (`src/parts/mail.bravo`) against. The header block comes as text (the app made it so
//! with `from_utf8_lossy`).

/// `parse`'s reading of a message's own headers, and `Message::who`: (from, who as a name,
/// to, cc, subject, message id, date, seconds since 1970).
pub fn message(block: &str) -> (String, String, String, String, String, String, String, i64) {
    let hs = parse_headers(block);
    let date = header(&hs, "date");
    let from = decode_words(&header(&hs, "from"));
    let name = display_name(&from);
    (from, name, decode_words(&header(&hs, "to")), decode_words(&header(&hs, "cc")), decode_words(&header(&hs, "subject")), header(&hs, "message-id"), date.clone(), parse_date(&date))
}

/// `parse_part`'s reading of a part's headers: (type, transfer encoding, disposition, file
/// name, character set, boundary).
pub fn part_head(block: &str) -> (String, String, String, Option<String>, String, Option<String>) {
    let hs = parse_headers(block);
    let ct = header(&hs, "content-type");
    let (mime, params) = content_type(&ct);
    let enc = header(&hs, "content-transfer-encoding").to_ascii_lowercase();
    let disp = header(&hs, "content-disposition").to_ascii_lowercase();
    let filename = param(&params, "name").or_else(|| disp_filename(&header(&hs, "content-disposition")));
    (mime, enc, disp, filename, param(&params, "charset").unwrap_or_default(), param(&params, "boundary"))
}

/// Headers as (lower-case name, value), with folded lines joined.
pub fn parse_headers(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            // A continuation of the header before.
            if let Some(last) = out.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim_start());
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            out.push((name.trim().to_ascii_lowercase(), value.trim().into()));
        }
    }
    out
}

pub fn header(hs: &[(String, String)], name: &str) -> String {
    hs.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_default()
}

pub fn content_type(ct: &str) -> (String, Vec<(String, String)>) {
    let mut it = ct.split(';');
    let mime = it.next().unwrap_or("").trim().to_ascii_lowercase();
    let mime = if mime.is_empty() { String::from("text/plain") } else { mime };
    let params = it.filter_map(parse_param).collect();
    (mime, params)
}

pub fn parse_param(s: &str) -> Option<(String, String)> {
    let (k, v) = s.split_once('=')?;
    let v = v.trim();
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
    Some((k.trim().to_ascii_lowercase(), String::from(v)))
}

pub fn param(params: &[(String, String)], name: &str) -> Option<String> {
    // RFC 2231 may split or encode a value (name*, name*0, name*0*); take name or name*0,
    // and decode a leading "charset'lang'" if present.
    if let Some((_, v)) = params.iter().find(|(k, _)| k == name) {
        return Some(decode_words(v));
    }
    let star = format!("{name}*");
    if let Some((_, v)) = params.iter().find(|(k, _)| *k == star || k.starts_with(&format!("{name}*0"))) {
        let raw = v.splitn(3, '\'').last().unwrap_or(v);
        return Some(pct_decode(raw));
    }
    None
}

pub fn disp_filename(disp: &str) -> Option<String> {
    let (_, params) = content_type(disp);
    param(&params, "filename")
}

pub fn default_name(mime: &str, n: usize) -> String {
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "application/pdf" => "pdf",
        _ => "dat",
    };
    format!("attachment {}.{}", n + 1, ext)
}

/// Keep an attachment's name safe to save (no path parts, not empty).
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let cleaned: String = base.chars().filter(|&c| c != '\0' && c != ':').collect();
    if cleaned.is_empty() {
        String::from("attachment")
    } else {
        cleaned
    }
}

pub fn b64_decode(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &c in src {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue, // whitespace, '=', newlines
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

pub fn hex(c: Option<u8>) -> Option<u8> {
    match c? {
        b'0'..=b'9' => Some(c? - b'0'),
        b'A'..=b'F' => Some(c? - b'A' + 10),
        b'a'..=b'f' => Some(c? - b'a' + 10),
        _ => None,
    }
}

pub fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let (Some(h), Some(l)) = (hex(b.get(i + 1).copied()), hex(b.get(i + 2).copied())) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Bytes in a named charset as a Rust String (UTF-8, Latin-1, Windows-1252, ASCII; else lossy
/// UTF-8).
pub fn decode_charset(data: &[u8], charset: &str) -> String {
    let cs = charset.trim().to_ascii_lowercase();
    if cs.is_empty() || cs.contains("utf-8") || cs.contains("utf8") || cs == "us-ascii" || cs == "ascii" {
        return String::from_utf8_lossy(data).into_owned();
    }
    if cs.contains("8859-1") || cs == "latin1" || cs.contains("8859_1") {
        return data.iter().map(|&b| b as char).collect();
    }
    if cs.contains("1252") {
        return data.iter().map(|&b| cp1252(b)).collect();
    }
    String::from_utf8_lossy(data).into_owned()
}

/// Windows-1252: Latin-1, but 0x80..0x9F are printable characters.
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    if (0x80..=0x9F).contains(&b) {
        HIGH[(b - 0x80) as usize]
    } else {
        b as char
    }
}

/// Decode a header value's "=?charset?B/Q?text?=" words into readable text. Plain stretches
/// (which may themselves be raw UTF-8) are kept as they are.
pub fn decode_words(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut plain_start = 0;
    let mut last_was_word = false;
    while i < b.len() {
        if b[i] == b'=' && b.get(i + 1) == Some(&b'?') {
            if let Some((text, span)) = decode_word(&b[i..]) {
                let plain = &s[plain_start..i];
                // Whitespace between two encoded words is dropped; other text is kept.
                if !(last_was_word && plain.trim().is_empty()) {
                    out.push_str(plain);
                }
                out.push_str(&text);
                i += span;
                plain_start = i;
                last_was_word = true;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&s[plain_start..]);
    out
}

/// One "=?charset?enc?text?=" word: the decoded text and how many bytes it spanned.
fn decode_word(b: &[u8]) -> Option<(String, usize)> {
    // =?charset?E?encoded?=
    let rest = &b[2..];
    let q1 = rest.iter().position(|&c| c == b'?')?;
    let charset = core::str::from_utf8(&rest[..q1]).ok()?;
    let enc = *rest.get(q1 + 1)?;
    if rest.get(q1 + 2) != Some(&b'?') {
        return None;
    }
    let after = &rest[q1 + 3..];
    let end = find(after, b"?=")?;
    let text = &after[..end];
    let bytes = match enc.to_ascii_uppercase() {
        b'B' => b64_decode(text),
        b'Q' => qp_word(text),
        _ => return None,
    };
    let span = 2 + q1 + 3 + end + 2;
    Some((decode_charset(&bytes, charset), span))
}

/// The "Q" encoding of an encoded word: like quoted-printable, but '_' is a space.
fn qp_word(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            b'_' => {
                out.push(b' ');
                i += 1;
            }
            b'=' if i + 2 < src.len() => {
                if let (Some(h), Some(l)) = (hex(Some(src[i + 1])), hex(Some(src[i + 2]))) {
                    out.push(h << 4 | l);
                    i += 3;
                } else {
                    out.push(b'=');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&i| &haystack[i..i + needle.len()] == needle)
}

/// A From/To value's display part ("Ada Lovelace <ada@x>" -> "Ada Lovelace"; a bare address
/// as itself).
pub fn display_name(addr: &str) -> String {
    let a = addr.trim();
    if let Some(lt) = a.find('<') {
        let name = a[..lt].trim().trim_matches('"').trim();
        if !name.is_empty() {
            return String::from(name);
        }
        if let Some(gt) = a.find('>') {
            return a[lt + 1..gt].trim().into();
        }
    }
    String::from(a)
}

/// Seconds since 1970 from an RFC 5322 Date header (0 if it can't be read), for sorting.
pub fn parse_date(s: &str) -> i64 {
    parse_date_opt(s).unwrap_or(0)
}

fn parse_date_opt(s: &str) -> Option<i64> {
    // [DOW,] DD Mon YYYY HH:MM[:SS] +ZZZZ
    let s = s.split(',').last().unwrap_or(s).trim();
    let mut it = s.split_whitespace();
    let day: i64 = it.next()?.parse().ok()?;
    let mon = month(it.next()?)?;
    let y: i64 = it.next()?.parse().ok()?;
    let year = if y < 70 {
        2000 + y
    } else if y < 100 {
        1900 + y
    } else {
        y
    };
    let time = it.next().unwrap_or("00:00:00");
    let mut tp = time.split(':');
    let h: i64 = tp.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mi: i64 = tp.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let sec: i64 = tp.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let zoff = zone_offset(it.next().unwrap_or("+0000"));
    let days = days_from_civil(year, mon, day);
    Some(days * 86400 + h * 3600 + mi * 60 + sec - zoff)
}

fn month(m: &str) -> Option<i64> {
    let m = m.get(..3)?.to_ascii_lowercase();
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|&x| x == m).map(|i| i as i64 + 1)
}

fn zone_offset(z: &str) -> i64 {
    let z = z.trim();
    if let Some(sign) = z.strip_prefix('+').map(|r| (1i64, r)).or_else(|| z.strip_prefix('-').map(|r| (-1i64, r))) {
        if sign.1.len() >= 4 {
            let h: i64 = sign.1[..2].parse().unwrap_or(0);
            let m: i64 = sign.1[2..4].parse().unwrap_or(0);
            return sign.0 * (h * 3600 + m * 60);
        }
    }
    match z {
        "UT" | "GMT" | "Z" | "UTC" => 0,
        "EST" => -5 * 3600,
        "EDT" => -4 * 3600,
        "CST" => -6 * 3600,
        "CDT" => -5 * 3600,
        "MST" => -7 * 3600,
        "MDT" => -6 * 3600,
        "PST" => -8 * 3600,
        "PDT" => -7 * 3600,
        _ => 0,
    }
}

/// Days from 1970-01-01 to this date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
