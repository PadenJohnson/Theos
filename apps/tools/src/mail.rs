//! Reading email, the offline way. Theos has no internet by design, so "email" here is the
//! mailbox files that Gmail, Outlook, Apple Mail and Thunderbird can save and that someone
//! brings on a USB stick: a single message (`.eml`) or a whole mailbox of them (`.mbox`).
//!
//! This turns one message's bytes into a `Message`: the headers people care about (From, To,
//! Subject, Date — decoded from whatever language and encoding they were written in), the
//! text to read, and the attachments to save. A message is laid out as headers, a blank line,
//! then a body; the body may be one piece of text, or many "MIME" parts (some text, some
//! files) nested inside each other. `messages` splits an mbox into its messages first.
//!
//! What a message says about itself (its headers, the words in them in any language, names,
//! dates, each part's type and file name) is the kernel's part in Bravo `parts/mail.bravo`,
//! asked through `call::PART`; the bytes (mailboxes, parts, transfer encodings, attachments)
//! are worked here.
//!
//! Nothing is ever sent — Theos only reads these files. The Mail app can save a message you
//! write as a `.eml` file, to send from a computer that is online.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::Val;

/// One email message.
#[derive(Clone, Default)]
pub struct Message {
    pub from: String,
    /// Who it's from, as a name (`display_name`).
    pub name: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    /// The Date header as written (empty if none).
    pub date: String,
    /// Seconds since 1970 from the Date header (0 if it couldn't be read): for sorting.
    pub epoch: i64,
    pub message_id: String,
    /// The message to read, as plain text (HTML stripped to text when that's all there was).
    pub text: String,
    /// The raw HTML body, when the message had one (for the reader to show richly).
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
}

/// A file attached to a message.
#[derive(Clone)]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

impl Message {
    /// A one-line "who it's from" with no address angle-brackets, for a list.
    pub fn who(&self) -> String {
        self.name.clone()
    }
}

/// Every message in a file: an mbox split into its messages, or a single `.eml` as one.
pub fn messages(raw: &[u8]) -> Vec<Message> {
    let starts = mbox_starts(raw);
    if starts.is_empty() {
        return if raw.iter().any(|&b| b != b'\r' && b != b'\n' && b != b' ') { vec![parse(raw)] } else { Vec::new() };
    }
    let mut out = Vec::new();
    for w in 0..starts.len() {
        let from_line_end = raw[starts[w]..].iter().position(|&b| b == b'\n').map_or(raw.len(), |p| starts[w] + p + 1);
        let end = starts.get(w + 1).copied().unwrap_or(raw.len());
        if from_line_end < end {
            out.push(parse(&unescape_mbox(&raw[from_line_end..end])));
        }
        if out.len() >= 50_000 {
            break;
        }
    }
    out
}

/// Where each message starts in an mbox (a line beginning "From "), or empty if it isn't one.
fn mbox_starts(raw: &[u8]) -> Vec<usize> {
    // An mbox begins with "From " at the very start; messages after it begin with "From "
    // right after a blank line.
    if !raw.starts_with(b"From ") {
        return Vec::new();
    }
    let mut out = vec![0usize];
    let mut i = 0;
    while i + 1 < raw.len() {
        if raw[i] == b'\n' {
            // A blank line, then "From " at the next line.
            let mut j = i + 1;
            if raw.get(j) == Some(&b'\r') {
                j += 1;
            }
            if raw.get(j) == Some(&b'\n') {
                let k = j + 1;
                if raw[k..].starts_with(b"From ") {
                    out.push(k);
                }
            }
        }
        i += 1;
    }
    out
}

/// Undo an mbox's escaping of body lines that began with "From " (stored as ">From ").
fn unescape_mbox(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut at_line_start = true;
    let mut i = 0;
    while i < body.len() {
        if at_line_start && body[i] == b'>' {
            // ">...>From " at a line start had a '>' added; drop one before "From".
            let mut j = i;
            while body.get(j) == Some(&b'>') {
                j += 1;
            }
            if body[j..].starts_with(b"From ") {
                out.extend_from_slice(&body[i + 1..j]);
                out.extend_from_slice(b"From ");
                i = j + 5;
                at_line_start = false;
                continue;
            }
        }
        out.push(body[i]);
        at_line_start = body[i] == b'\n';
        i += 1;
    }
    out
}

/// Parse one message (headers, then a body of one or more MIME parts).
pub fn parse(raw: &[u8]) -> Message {
    let mut msg = Message::default();
    let (headers, body) = split(raw);
    let block = String::from_utf8_lossy(headers).into_owned();
    if let Some(h) = ask("message", vec![Val::Text(block.clone())]) {
        let t = |k: usize| h.field(k).text();
        (msg.from, msg.name, msg.to, msg.cc, msg.subject, msg.message_id, msg.date) = (t(0), t(1), t(2), t(3), t(4), t(5), t(6));
        msg.epoch = h.field(7).whole();
    }
    parse_part(&block, body, &mut msg, 0);
    if msg.text.is_empty() {
        if let Some(h) = &msg.html {
            msg.text = strip_html(h);
        }
    }
    msg
}

fn ask(function: &str, args: Vec<Val>) -> Option<Val> {
    crate::parts::ask("mail", function, args)
}

/// Split bytes into the header block and the body (at the first blank line).
fn split(raw: &[u8]) -> (&[u8], &[u8]) {
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\n' {
            let mut j = i + 1;
            if raw.get(j) == Some(&b'\r') {
                j += 1;
            }
            if raw.get(j) == Some(&b'\n') {
                return (&raw[..i + 1], &raw[j + 1..]);
            }
        }
        i += 1;
    }
    (raw, &[])
}

/// Parse a part: multipart (split and recurse), text (into the body), or an attachment. Its
/// headers (`block`) say which, as the part reads them (`part_head`).
fn parse_part(block: &str, body: &[u8], msg: &mut Message, depth: u32) {
    if depth > 24 {
        return;
    }
    let Some(h) = ask("part_head", vec![Val::Text(String::from(block))]) else { return };
    let text = |v: &Val| match v {
        Val::Nothing => None,
        v => Some(v.text()),
    };
    let (mime, enc, disp, filename, charset, boundary) = (h.field(0).text(), h.field(1).text(), h.field(2).text(), text(h.field(3)), h.field(4).text(), text(h.field(5)));

    if mime.starts_with("multipart/") {
        let Some(boundary) = boundary else { return };
        for part in split_multipart(body, boundary.as_bytes()) {
            let (ph, pb) = split(part);
            parse_part(&String::from_utf8_lossy(ph), pb, msg, depth + 1);
        }
        return;
    }
    if mime == "message/rfc822" {
        // An attached message: show it as an attachment to save, named sensibly.
        let data = decode_body(body, &enc);
        add_attachment(msg, filename.unwrap_or_else(|| String::from("message.eml")), "message/rfc822", data);
        return;
    }

    let is_attachment = disp.starts_with("attachment") || (filename.is_some() && !mime.starts_with("text/"));
    let data = decode_body(body, &enc);
    if !is_attachment && mime == "text/plain" {
        let text = decode_charset(&data, &charset);
        if !msg.text.is_empty() {
            msg.text.push_str("\n\n");
        }
        msg.text.push_str(text.trim_end_matches(['\r', '\n']));
    } else if !is_attachment && mime == "text/html" {
        let html = decode_charset(&data, &charset);
        if msg.html.is_none() {
            msg.html = Some(html);
        }
    } else if !data.is_empty() {
        let name = filename.unwrap_or_else(|| ask("default_name", vec![Val::Text(mime.clone()), Val::Whole(msg.attachments.len() as i64)]).map_or_else(|| String::from("attachment"), |v| v.text()));
        add_attachment(msg, name, &mime, data);
    }
}

fn add_attachment(msg: &mut Message, name: String, mime: &str, data: Vec<u8>) {
    if data.len() > 256 << 20 || msg.attachments.len() >= 200 {
        return;
    }
    let name = ask("safe_name", vec![Val::Text(name)]).map_or_else(|| String::from("attachment"), |v| v.text());
    msg.attachments.push(Attachment { name, mime: String::from(mime), data });
}

/// Split a multipart body on its boundary into the parts between `--boundary` lines.
fn split_multipart<'a>(body: &'a [u8], boundary: &[u8]) -> Vec<&'a [u8]> {
    let mut sep = Vec::with_capacity(boundary.len() + 2);
    sep.extend_from_slice(b"--");
    sep.extend_from_slice(boundary);
    let mut parts = Vec::new();
    let mut search = 0;
    let mut start: Option<usize> = None;
    while let Some(rel) = find(&body[search..], &sep) {
        let at = search + rel;
        // The separator must be at the start of a line.
        let line_start = at == 0 || body[at - 1] == b'\n';
        if line_start {
            if let Some(s) = start.take() {
                // The part ends just before the CRLF that precedes this boundary.
                let mut e = at;
                if e >= 1 && body[e - 1] == b'\n' {
                    e -= 1;
                }
                if e >= 1 && body[e - 1] == b'\r' {
                    e -= 1;
                }
                parts.push(&body[s..e.max(s)]);
            }
            let after = at + sep.len();
            if body.get(after..after + 2) == Some(b"--") {
                break; // the closing boundary
            }
            // Skip the rest of the boundary line to the body of the next part.
            let nl = body[after..].iter().position(|&b| b == b'\n').map_or(body.len(), |p| after + p + 1);
            start = Some(nl);
            search = nl;
        } else {
            search = at + sep.len();
        }
        if parts.len() >= 10_000 {
            break;
        }
    }
    parts
}







// ---- transfer encodings ------------------------------------------------------------------

fn decode_body(body: &[u8], enc: &str) -> Vec<u8> {
    match enc.trim() {
        "base64" => b64_decode(body),
        "quoted-printable" => qp_decode(body),
        _ => body.to_vec(),
    }
}

fn b64_decode(src: &[u8]) -> Vec<u8> {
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

fn qp_decode(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        let c = src[i];
        if c == b'=' {
            if src.get(i + 1) == Some(&b'\r') && src.get(i + 2) == Some(&b'\n') {
                i += 3; // a soft line break
                continue;
            }
            if src.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if let (Some(h), Some(l)) = (hex(src.get(i + 1).copied()), hex(src.get(i + 2).copied())) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn hex(c: Option<u8>) -> Option<u8> {
    match c? {
        b'0'..=b'9' => Some(c? - b'0'),
        b'A'..=b'F' => Some(c? - b'A' + 10),
        b'a'..=b'f' => Some(c? - b'a' + 10),
        _ => None,
    }
}


// ---- character sets ----------------------------------------------------------------------

/// Bytes in a named charset as a Rust String (UTF-8, Latin-1, Windows-1252, ASCII; else lossy
/// UTF-8).
fn decode_charset(data: &[u8], charset: &str) -> String {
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

// ---- helpers -----------------------------------------------------------------------------

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&i| &haystack[i..i + needle.len()] == needle)
}


/// A rough HTML-to-text for the message list and for reading when there is no plain part.
/// (The Mail app lays out the real HTML itself for rich display.)
fn strip_html(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let end = lower[i..].find('>').map(|p| i + p).unwrap_or(bytes.len());
            let raw = lower[i + 1..end].trim();
            let closing = raw.starts_with('/');
            let tag = raw.trim_start_matches('/').split([' ', '\t', '\r', '\n']).next().unwrap_or("");
            if matches!(tag, "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "blockquote") && !out.ends_with('\n') {
                out.push('\n');
            }
            // Drop the contents of these elements (only on the opening tag).
            if !closing && matches!(tag, "style" | "script" | "head" | "title") {
                let close = format!("</{tag}");
                i = lower[end..].find(&close).map(|p| end + p).unwrap_or(bytes.len());
                continue;
            }
            i = end + 1;
            continue;
        }
        // Copy a run of text up to the next tag (UTF-8 safe).
        let next = html[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
        out.push_str(&html[i..next]);
        i = next;
    }
    let decoded = crate::html::decode_entities(&out);
    let mut tidy = String::new();
    for line in decoded.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !tidy.is_empty() && !tidy.ends_with("\n\n") {
                tidy.push('\n');
            }
        } else {
            tidy.push_str(t);
            tidy.push('\n');
        }
    }
    tidy.trim().into()
}
