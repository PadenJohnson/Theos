//! PDF files: the way round one and a new one written, in Bravo (`src/pdf/pdf.bravo` and the files
//! it uses, asked through `src/pdf/file.rs` and `edit.rs`), held to the Rust that did it until 24
//! December 2026 (`reference/pdf`). First its pieces by themselves: MD5, SHA-256, SHA-384,
//! SHA-512, RC4 and AES on bytes of every length, streams' packings on packed and damaged bytes,
//! things of every kind from made-up text. Then whole files: this computer's own, and made-up
//! ones laid out in every way there is (tables of lines, straight and crooked; tables as streams;
//! things packed in streams; files written to again; every kind of lock), as they are and
//! damaged. Of each: whether it opens and what it says if not, its pages, what it says of
//! itself, its title, and every thing by its number, a stream's bytes too. Then new files written
//! from their pages, turned, with photos and with things added on top: every byte.

use crate::host_parts::{ask_values, Value};
use crate::pdf_new::{file as new, obj as new_obj};
use crate::reference::pdf::{crypt, file as old, filter, obj as old_obj};
use crate::six::Dice;
use crate::Score;

fn bytes(b: &[u8]) -> Value {
    Value::of_bytes(b.to_vec())
}

/// What only the check asks for: a program round the reader's files.
const PIECES: &str = r#"
use machine
use "pdf"

record Came
    at: whole
    there: truth
    what: Thing
end

function read_at(d: list of byte, at: whole) returns Came
    var r = reading(at)
    if have t = thing(d, change r, 0) then
        return Came(at: r.at, there: true, what: t)
    end
    return Came(at: r.at, there: false, what: nought)
end

function unpacked_as(about: list of byte, packed: list of byte) returns Unpacked
    var r = reading(0)
    if have t = thing(about, change r, 0) then
        return unpacked_by(pairs_of(t) or else [], packed)
    end
    return Unpacked(bytes: [], left: "?")
end

function begins_of(long: truth) returns list of text
    if long then
        return sha512_begins
    end
    return sha384_begins
end
"#;

fn asked(function: &str, args: Vec<Value>) -> Option<Vec<u8>> {
    ask_values("pieces", function, args).map(|v| match &v {
        Value::Bytes(b) => b.0.clone(),
        v => v.items().iter().map(|i| i.whole() as u8).collect(),
    })
}

// ---- its pieces ------------------------------------------------------------------------------------

/// The sums, locks and packings, each on many rows of bytes.
fn pieces() -> Result<usize, String> {
    let mut d = Dice(0x9d_f001);
    let mut tried = 0;
    let sines = ask_values("pieces", "md5_sines", vec![]).ok_or("no sines")?;
    let tables = ask_values("pieces", "aes_tables", vec![]).ok_or("no tables")?;
    let mut same = |what: &str, was: Vec<u8>, now: Option<Vec<u8>>| {
        tried += 1;
        if now.as_ref() == Some(&was) {
            Ok(())
        } else {
            let at = now.as_ref().and_then(|n| was.iter().zip(n).position(|(a, b)| a != b));
            Err(format!("{}: Rust {} bytes {:02x?}, Bravo {:?} bytes, first different at {:?}", what, was.len(), &was[..was.len().min(16)], now.as_ref().map(|n| n.len()), at))
        }
    };
    for n in (0..300usize).chain([1000, 4096, 65_537]) {
        let b: Vec<u8> = (0..n).map(|_| d.next() as u8).collect();
        same(&format!("MD5 of {} bytes", n), crypt::md5(&b).to_vec(), asked("md5", vec![bytes(&b), sines.clone()]))?;
        same(&format!("SHA-256 of {} bytes", n), crypt::sha256(&b).to_vec(), asked("sha256", vec![bytes(&b)]))?;
        let begins = |name: &str| ask_values("pieces", "begins_of", vec![Value::Truth(name == "512")]);
        if let (Some(a), Some(b2)) = (begins("384"), begins("512")) {
            same(&format!("SHA-384 of {} bytes", n), crypt::sha384(&b), asked("sha512", vec![bytes(&b), a, Value::Whole(48)]))?;
            same(&format!("SHA-512 of {} bytes", n), crypt::sha512(&b), asked("sha512", vec![bytes(&b), b2, Value::Whole(64)]))?;
        }
        let key: Vec<u8> = (0..5 + d.below(12)).map(|_| d.next() as u8).collect();
        same(&format!("RC4 of {} bytes", n), crypt::rc4(&key, &b), asked("rc4", vec![bytes(&key), bytes(&b)]))?;
        for long in [16usize, 24, 32] {
            let key: Vec<u8> = (0..long).map(|_| d.next() as u8).collect();
            let iv: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
            same(&format!("AES-{} locking {} bytes", long * 8, n), crypt::aes_cbc_raw(&key, &iv, &b, true), asked("cbc_closed", vec![tables.clone(), bytes(&key), bytes(&iv), bytes(&b)]))?;
            same(&format!("AES-{} unlocking {} bytes", long * 8, n), crypt::aes_cbc_raw(&key, &iv, &b, false), asked("cbc_opened", vec![tables.clone(), bytes(&key), bytes(&iv), bytes(&b), Value::Whole(1)]))?;
        }
    }
    // Streams' packings: a dictionary as text, read by both, and bytes packed that way.
    for k in 0..1500 {
        let n = [0usize, 1, 7, 100, 3000, 40_000][d.below(6) as usize];
        let kind = d.below(4);
        let plain: Vec<u8> = (0..n).map(|i| if kind == 0 { (i / 5000) as u8 } else if d.below(3) == 0 { d.next() as u8 } else { (i / 7) as u8 }).collect();
        let (name, mut packed) = match d.below(8) {
            0 | 1 | 2 => ("/FlateDecode", bravotest::flate::deflate_zlib(&plain)),
            7 => ("/FlateDecode", stored(&plain)),
            3 => ("/ASCII85Decode", ascii85(&plain, d.below(2) == 0)),
            4 => ("/ASCIIHexDecode", plain.iter().flat_map(|b| format!("{:02x}{}", b, if b % 9 == 0 { "\n" } else { "" }).into_bytes()).chain(*b">").collect()),
            5 => ("/RunLengthDecode", runs(&plain, &mut d)),
            _ => ("/LZWDecode", lzw(&plain, 1, d.below(2) == 0)),
        };
        if d.below(3) == 0 && !packed.is_empty() {
            for _ in 0..1 + d.below(3) {
                let at = d.below(packed.len() as u64) as usize;
                packed[at] = d.next() as u8;
            }
            if d.below(3) == 0 {
                packed.truncate(d.below(packed.len() as u64) as usize);
            }
        }
        let parms = match d.below(4) {
            0 => String::new(),
            1 => format!("/DecodeParms <</Predictor {} /Colors {} /BitsPerComponent {} /Columns {}>>", [1, 2, 10, 12, 15][d.below(5) as usize], 1 + d.below(4), [1, 4, 8, 8, 16][d.below(5) as usize], 1 + d.below(300)),
            2 => format!("/DP [<</Columns {} /Predictor 12 /EarlyChange {}>>]", 1 + d.below(40), d.below(2)),
            _ => String::from("/DecodeParms [null <</Predictor 12>>]"),
        };
        let short = match name {
            "/FlateDecode" => "/Fl",
            "/ASCII85Decode" => "/A85",
            "/ASCIIHexDecode" => "/AHx",
            "/RunLengthDecode" => "/RL",
            _ => "/LZW",
        };
        let name = if d.below(3) == 0 { short } else { name };
        let about = match d.below(5) {
            // (Written as letters first, and each packing with details of its own.)
            1 => {
                packed = packed.iter().flat_map(|b| format!("{:02X}", b).into_bytes()).chain(*b">").collect();
                format!("<</Filter [/ASCIIHexDecode {}] /DecodeParms [<</Predictor 12 /Columns 3 /EarlyChange 0>> {}]>>", name, ["null", "<</Predictor 15 /Columns 7>>", "<</EarlyChange 0>>"][d.below(3) as usize])
            }
            0 => format!("<</Filter [{} {}] {}>>", name, ["/DCTDecode", "/Crypt", "/AHx", "null"][d.below(4) as usize], parms),
            _ => format!("<</F {} {}>>", name, parms),
        };
        let mut lx = old_obj::Lexer::new(about.as_bytes(), 0);
        let Some(old_obj::Obj::Dict(dict)) = lx.obj() else { return Err(String::from("the test's own dictionary")) };
        let Ok((was, left)) = std::panic::catch_unwind(|| filter::decode(&dict, &packed)) else { continue };
        let Some(v) = ask_values("pieces", "unpacked_as", vec![bytes(about.as_bytes()), bytes(&packed)]) else { return Err(format!("round {}: {} not unpacked", k, about)) };
        same(&format!("round {}: {} of {} bytes from {}", k, about, packed.len(), n), was, v.field(0).map(|b| b.bytes().to_vec()))?;
        let is_left = v.field(1).map_or("", Value::text);
        if left.as_ref().map_or(String::new(), |l| String::from_utf8_lossy(&l.0).into_owned()) != is_left {
            return Err(format!("{}: left {:?}, not {:?}", about, is_left, left.map(|l| l.0)));
        }
    }
    // (25 December, night) Bytes as letters whose last group is short, with letters that aren't any
    // (the ones just past the last that is, among them); and what a predictor took away, a
    // first row of each kind, whole rows and one cut short.
    for k in 0..8000 {
        let (about, packed) = if k % 2 == 0 {
            let plain: Vec<u8> = (0..1 + d.below(11)).map(|_| d.next() as u8).collect();
            let mut packed = ascii85(&plain, d.below(2) == 0);
            if d.below(3) == 0 {
                let at = d.below(packed.len() as u64) as usize;
                packed[at] = *d.pick(&[118u8, 119, 121, 122, 32, 10, 126, 33, 117]);
            }
            (String::from("<</Filter /ASCII85Decode>>"), packed)
        } else {
            let (colours, bits, across) = (1 + d.below(4) as usize, *d.pick(&[1usize, 4, 8, 8, 16]), 1 + d.below(12) as usize);
            let long = (colours * bits * across).div_ceil(8);
            let mut plain = Vec::new();
            for row in 0..1 + d.below(5) {
                plain.push(if row == 0 { (k / 2 % 6) as u8 } else { d.below(6) as u8 });
                plain.extend((0..long).map(|_| if d.below(4) == 0 { 0 } else { d.next() as u8 }));
            }
            if d.below(5) == 0 {
                plain.truncate(d.below(plain.len() as u64 + 1) as usize);
            }
            (format!("<</Filter /FlateDecode /DecodeParms <</Predictor 15 /Colors {} /BitsPerComponent {} /Columns {}>>>>", colours, bits, across), stored(&plain))
        };
        let mut lx = old_obj::Lexer::new(about.as_bytes(), 0);
        let Some(old_obj::Obj::Dict(dict)) = lx.obj() else { return Err(String::from("the test's own dictionary")) };
        let Ok((was, _)) = std::panic::catch_unwind(|| filter::decode(&dict, &packed)) else { continue };
        let Some(v) = ask_values("pieces", "unpacked_as", vec![bytes(about.as_bytes()), bytes(&packed)]) else { return Err(format!("more, round {}: {} not unpacked", k, about)) };
        same(&format!("more, round {}: {} of {:?}", k, about, packed), was, v.field(0).map(|b| b.bytes().to_vec()))?;
    }
    Ok(tried)
}

fn ascii85(b: &[u8], z: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for c in b.chunks(4) {
        let mut four = [0u8; 4];
        four[..c.len()].copy_from_slice(c);
        let mut v = u32::from_be_bytes(four);
        if v == 0 && c.len() == 4 && z {
            out.push(b'z');
            continue;
        }
        let mut five = [0u8; 5];
        for x in five.iter_mut().rev() {
            *x = b'!' + (v % 85) as u8;
            v /= 85;
        }
        out.extend(&five[..c.len() + 1]);
    }
    out.extend(b"~>");
    out
}

fn runs(b: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let same = b[at..].iter().take(128).take_while(|x| **x == b[at]).count();
        if same > 2 {
            out.extend([(257 - same) as u8, b[at]]);
            at += same;
        } else {
            let n = (1 + d.below(128) as usize).min(b.len() - at);
            out.push(n as u8 - 1);
            out.extend(&b[at..at + n]);
            at += n;
        }
    }
    out.push(128);
    out
}

/// Deflate that packs nothing: blocks as they are.
fn stored(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut parts = b.chunks(9000).peekable();
    while let Some(p) = parts.next() {
        out.push(parts.peek().is_none() as u8);
        out.extend((p.len() as u16).to_le_bytes());
        out.extend((!(p.len() as u16)).to_le_bytes());
        out.extend(p);
    }
    out
}

/// (LZW as PDF has it, its codes growing one early. `full`: its table let fill up and kept, where
/// other writers begin another.)
fn lzw(b: &[u8], early: usize, full: bool) -> Vec<u8> {
    let (mut out, mut held, mut n) = (Vec::new(), 0u64, 0u32);
    let mut put = |code: usize, bits: u32| {
        held = held << bits | code as u64;
        n += bits;
        while n >= 8 {
            n -= 8;
            out.push((held >> n) as u8);
        }
        held &= (1 << n) - 1;
        (n, held)
    };
    let mut table: std::collections::HashMap<Vec<u8>, usize> = (0..256).map(|i| (vec![i as u8], i)).collect();
    let mut next = 258;
    let mut bits = 9;
    put(256, 9);
    let mut cur: Vec<u8> = Vec::new();
    for &c in b {
        let mut more = cur.clone();
        more.push(c);
        if table.contains_key(&more) {
            cur = more;
            continue;
        }
        put(table[&cur], bits);
        if next < 4096 {
            table.insert(more, next);
            next += 1;
        }
        bits = if next + early > 2048 { 12 } else if next + early > 1024 { 11 } else if next + early > 512 { 10 } else { 9 };
        if next >= 4094 && !full {
            put(256, 12);
            table = (0..256).map(|i| (vec![i as u8], i)).collect();
            next = 258;
            bits = 9;
        }
        cur = vec![c];
    }
    if !cur.is_empty() {
        put(table[&cur], bits);
    }
    let (left, h) = put(257, bits);
    if left > 0 {
        out.push((h << (8 - left)) as u8);
    }
    out
}

// ---- things from text ---------------------------------------------------------------------------------

/// Made-up text of a PDF's things: mostly as it should be, and odd.
fn some_text(d: &mut Dice, deep: u32) -> String {
    let odd = d.below(12) == 0;
    match d.below(if deep > 4 { 9 } else { 13 }) {
        0 => ["0", "1", "-7", "+5", "42", "65535", "4294967296", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "99999999999999999999999", "000000000000000000000017", "1234567890123456789"][d.below(13) as usize].into(),
        1 => format!("{}", d.below(100_000)),
        2 => ["1.5", "-.002", ".", "-", "+", "--5", "5-3", "0.0.1", "1e5", "3.", "+-12.75", "1.7976931348623157", "123456789.987654321", "12E", "-0.0", "0.1", "33.333333"][d.below(17) as usize].into(),
        3 => format!("{}.{}", d.below(1000), d.below(100_000)),
        4 => ["true", "false", "null", "trueish", "R", "obj", "endobj", "x", "BT", "*", "'"][d.below(11) as usize].into(),
        5 => format!("/{}", ["Type", "A#20B", "Caf#c3#a9", "A#4", "A#zz", "", "Name;_Specified=By.Him", "#", "\u{e9}", "Kids"][d.below(10) as usize]),
        6 => format!("({})", ["a text", "with (one) inside", "\\101\\1012\\8\\7", "a line\\\ngoes on", "a line\\\r\ngoes on", "\\n\\r\\t\\b\\f\\(\\)\\\\", "", "caf\u{e9}", "un(balanced", "\\400"][d.below(10) as usize]),
        7 => format!("<{}>", ["48656c6c6f", "4 8 6", "", "4G8", "ABCDEF0", "zz"][d.below(6) as usize]),
        8 => format!("{} {} R", d.below(40), [0u32, 1, 2, 0, 0, 70_000][d.below(6) as usize]),
        9 | 10 => {
            let n = d.below(6);
            let inside: Vec<String> = (0..n).map(|_| some_text(d, deep + 1)).collect();
            format!("[{}{}", inside.join(["", " ", "  ", "\n", "\r\n", " % a note ]\n"][d.below(6) as usize]), if odd { "" } else { "]" })
        }
        _ => {
            let n = d.below(6);
            let inside: Vec<String> = (0..n).map(|_| format!("/{}{}{}", ["Type", "Kids", "Length", "A", "B", "Parent"][d.below(6) as usize], ["", " ", "\n"][d.below(3) as usize], some_text(d, deep + 1))).collect();
            format!("<<{}{}", inside.join([" ", "", "\n"][d.below(3) as usize]), if odd { "" } else { ">>" })
        }
    }
}

/// A thing as the Rust read it against one as the new files have it.
pub(crate) fn same_thing(a: &old_obj::Obj, b: &new_obj::Obj) -> bool {
    use new_obj::Obj as N;
    use old_obj::Obj as O;
    match (a, b) {
        (O::Null, N::Null) => true,
        (O::Bool(x), N::Bool(y)) => x == y,
        (O::Int(x), N::Int(y)) => x == y,
        (O::Real(x), N::Real(y)) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
        (O::Name(x), N::Name(y)) | (O::Str(x), N::Str(y)) => x == y,
        (O::Array(x), N::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_thing(p, q)),
        (O::Dict(x), N::Dict(y)) => same_dict(x, y),
        (O::Stream(x, p), N::Stream(y, q)) => same_dict(x, y) && p == q,
        (O::Ref(x, g), N::Ref(y, h)) => x == y && g == h,
        _ => false,
    }
}

pub(crate) fn same_dict(a: &old_obj::Dict, b: &new_obj::Dict) -> bool {
    a.0.len() == b.0.len() && a.0.iter().zip(&b.0).all(|((k, v), (l, w))| k == l && same_thing(v, w))
}

pub(crate) fn short(s: String) -> String {
    s.chars().take(700).collect()
}

/// Things read from made-up text, and what comes after each, until the text's end.
fn things() -> Result<usize, String> {
    let mut d = Dice(0x7e87);
    let mut read = 0;
    for k in 0..6000 {
        let n = 1 + d.below(4);
        let parts: Vec<String> = (0..n).map(|_| some_text(&mut d, 0)).collect();
        let mut text: Vec<u8> = parts.join([" ", "", "\n", "\t", "\0", "%x\r"][d.below(6) as usize]).chars().map(|c| c as u8).collect();
        if k % 100 == 99 {
            // (One inside another, about as deep as is gone into.)
            let deep = 60 + d.below(12) as usize;
            let (open, close) = *d.pick(&[("[", "]"), ("<</A ", ">>"), ("[ <</B", ">> 1]")]);
            text = format!("{}{}{}", open.repeat(deep), some_text(&mut d, 4), close.repeat(deep)).chars().map(|c| c as u8).collect();
        }
        if d.below(5) == 0 && !text.is_empty() {
            for _ in 0..1 + d.below(3) {
                let at = d.below(text.len() as u64) as usize;
                text[at] = *d.pick(b"()<>[]{}/%#\\ \r\n0159.-+eERobjtrue\0\x80\xff");
            }
        }
        let mut lx = old_obj::Lexer::new(&text, 0);
        let mut at = 0i64;
        for _ in 0..20 {
            let was = lx.obj();
            let Some(v) = ask_values("pieces", "read_at", vec![bytes(&text), Value::Whole(at)]) else { return Err(format!("{:?} from {} stopped it", String::from_utf8_lossy(&text), at)) };
            at = v.field(0).map_or(-1, Value::whole);
            let there = v.field(1).is_some_and(Value::truth);
            let is = v.field(2).map(|t| new::obj(&[], t)).unwrap_or(new_obj::Obj::Null);
            read += 1;
            let fine = match &was {
                None => !there,
                Some(o) => there && same_thing(o, &is),
            };
            if !fine || at != lx.p as i64 {
                return Err(short(format!("text {} {:?}: Rust {:?} then at {}, Bravo {} {:?} then at {}", k, String::from_utf8_lossy(&text), was, lx.p, there, is, at)));
            }
            if lx.p >= text.len() {
                break;
            }
        }
    }
    Ok(read)
}

// ---- whole files --------------------------------------------------------------------------------------

/// A file opened and gone all through by the old reader (or why it couldn't be).
struct Was {
    file: Result<old::PdfFile, String>,
    things: Vec<old_obj::Obj>,
}

/// What differs between the two readers on a file (None: nothing), and how many things were
/// compared. `Err`: the old one stopped the program.
fn same_file(data: &[u8], most: u32) -> Result<(usize, Option<String>), String> {
    crate::host_parts::stops_taken();
    let (compared, wrong) = same_file_or(data, most)?;
    // (Told no answer, the reader goes on as if there were nothing: not to be taken for the same.)
    let stops = crate::host_parts::stops_taken();
    Ok((compared, wrong.or_else(|| stops.first().map(|s| format!("the program in Bravo stopped {} times: {}", stops.len(), s)))))
}

fn same_file_or(data: &[u8], most: u32) -> Result<(usize, Option<String>), String> {
    let was = std::panic::catch_unwind(|| {
        let file = old::PdfFile::open(data.to_vec());
        let things = file.as_ref().map_or(Vec::new(), |f| (0..most).map(|n| f.get(n)).collect());
        Was { file, things }
    })
    .map_err(|e| e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())?;
    let now = match std::panic::catch_unwind(|| new::PdfFile::open(data.to_vec())) {
        Ok(n) => n,
        Err(_) => return Ok((0, Some(String::from("the new reader panicked")))),
    };
    let (a, b) = match (&was.file, &now) {
        (Err(x), Err(y)) => return Ok((1, (x != y).then(|| format!("not opened: {:?} by the Rust, {:?} by Bravo", x, y)))),
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => return Ok((0, Some(format!("opened: {:?} by the Rust, {:?} by Bravo", a.as_ref().map(|f| f.pages.len()), b.as_ref().map(|f| f.pages.len()))))),
    };
    if !same_dict(&a.trailer, &b.trailer) {
        return Ok((0, Some(short(format!("the trailer: Rust {:?}, Bravo {:?}", a.trailer, b.trailer)))));
    }
    if a.encrypted() != b.encrypted() || a.title() != b.title() || a.pages.len() != b.pages.len() {
        return Ok((0, Some(format!("locked {} {}, title {:?} {:?}, pages {} {}", a.encrypted(), b.encrypted(), a.title(), b.title(), a.pages.len(), b.pages.len()))));
    }
    for (k, (p, q)) in a.pages.iter().zip(&b.pages).enumerate() {
        if p.id != q.id || p.rotate != q.rotate || p.media != q.media || p.crop != q.crop || !same_dict(&p.dict, &q.dict) || !same_dict(&p.resources, &q.resources) {
            return Ok((0, Some(short(format!("page {}: Rust {} {:?} {:?} {} {:?} {:?}, Bravo {} {:?} {:?} {} {:?} {:?}", k, p.id, p.media, p.crop, p.rotate, p.dict, p.resources, q.id, q.media, q.crop, q.rotate, q.dict, q.resources)))));
        }
    }
    let mut compared = a.pages.len();
    for (n, x) in was.things.iter().enumerate() {
        let y = b.get(n as u32);
        compared += 1;
        if !same_thing(x, &y) {
            return Ok((compared, Some(short(format!("thing {}: Rust {:?}, Bravo {:?}", n, x, y)))));
        }
        // (Its bytes unpacked, the same way as each other's: the unpacking is Rust's still.)
        if let old_obj::Obj::Stream(..) = x {
            let (p, q) = (a.stream_data(x).map(|s| s.1), b.stream_data(&y).map(|s| s.1));
            if p != q {
                return Ok((compared, Some(format!("stream {} unpacked: {:?} and {:?} bytes", n, p.map(|b| b.len()), q.map(|b| b.len())))));
            }
        }
    }
    Ok((compared, None))
}

/// How a made-up file is locked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    No,
    Rc40,
    Rc128,
    Way4(&'static str, &'static str),
    Way5(u8),
}

struct Key {
    how: How,
    key: Vec<u8>,
    about: String,
}

/// A lock with no password to open it, as a writer makes one: its file's key, and what its
/// dictionary says.
fn lock(how: How, id: &[u8], d: &mut Dice) -> Key {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{:02X}", x)).collect::<String>();
    let owner: Vec<u8> = (0..if matches!(how, How::Way5(_)) { 48 } else { 32 }).map(|_| d.next() as u8).collect();
    let may = -(d.below(4000) as i64) - 4;
    if let How::Way5(revision) = how {
        let key: Vec<u8> = (0..32).map(|_| d.next() as u8).collect();
        let salts: Vec<u8> = (0..16).map(|_| d.next() as u8).collect();
        let hash = |salt: &[u8]| if revision == 5 { crypt::sha256(salt).to_vec() } else { crypt::hash_r6(b"", salt, b"") };
        let mut user = hash(&salts[..8]);
        user.extend(&salts);
        let ue = crypt::aes_cbc_raw(&hash(&salts[8..]), &[0; 16], &key, true);
        let about = format!("<</Filter/Standard/V 5/R {}/Length 256/P {}/O<{}>/U<{}>/OE<{}>/UE<{}>/Perms<00>/StmF/StdCF/StrF/StdCF/CF<</StdCF<</CFM/AESV3/AuthEvent/DocOpen/Length 32>>>>>>", revision, may, hex(&owner), hex(&user), hex(&owner[..32]), hex(&ue));
        return Key { how, key, about };
    }
    let (revision, long) = match how {
        How::Rc40 => (2, 5),
        How::Rc128 => (3, 16),
        _ => (4, 16),
    };
    let whole = d.below(4) != 0;
    let mut said = crypt::PAD.to_vec();
    said.extend(&owner);
    said.extend((may as i32).to_le_bytes());
    said.extend(id);
    if revision == 4 && !whole {
        said.extend([0xFF; 4]);
    }
    let mut key = crypt::md5(&said)[..long].to_vec();
    if revision > 2 {
        for _ in 0..50 {
            key = crypt::md5(&key)[..long].to_vec();
        }
    }
    let user = if revision == 2 {
        crypt::rc4(&key, &crypt::PAD)
    } else {
        let mut h = crypt::PAD.to_vec();
        h.extend(id);
        let mut x = crypt::rc4(&key, &crypt::md5(&h));
        for i in 1..=19u8 {
            x = crypt::rc4(&key.iter().map(|b| b ^ i).collect::<Vec<_>>(), &x);
        }
        x.extend([0; 16]);
        x
    };
    let ways = match how {
        How::Way4(texts, streams) => format!("/CF<</Std<</CFM/AESV2/Length 16>>/Rc<</CFM/V2/Length {}>>/No<</CFM/None>>>>/StrF/{}/StmF/{}{}", [16, 128][d.below(2) as usize], texts, streams, if whole { "" } else { "/EncryptMetadata false" }),
        _ => String::new(),
    };
    let version = match how {
        How::Rc40 => 1,
        How::Rc128 => 2,
        _ => 4,
    };
    let about = format!("<</Filter/Standard/V {}/R {}{}/P {}/O<{}>/U<{}>{}>>", version, revision, if long == 16 { "/Length 128" } else { "" }, may, hex(&owner), hex(&user), ways);
    Key { how, key, about }
}

impl Key {
    /// Bytes of thing `n` locked, as a text or a stream.
    fn close(&self, b: &[u8], n: u32, generation: u16, stream: bool, d: &mut Dice) -> Vec<u8> {
        let aes = match self.how {
            How::No => return b.to_vec(),
            How::Rc40 | How::Rc128 => false,
            How::Way5(_) => true,
            How::Way4(texts, streams) => match if stream { streams } else { texts } {
                "Std" => true,
                "Rc" => false,
                _ => return b.to_vec(),
            },
        };
        let mut key = self.key.clone();
        if !matches!(self.how, How::Way5(_)) {
            key.extend(&n.to_le_bytes()[..3]);
            key.extend(generation.to_le_bytes());
            if aes {
                key.extend(b"sAlT");
            }
            let long = (self.key.len() + 5).min(16);
            key = crypt::md5(&key)[..long].to_vec();
        }
        if !aes {
            return crypt::rc4(&key, b);
        }
        let iv: [u8; 16] = core::array::from_fn(|_| d.next() as u8);
        let mut full = b.to_vec();
        let fill = 16 - full.len() % 16;
        full.extend(std::iter::repeat_n(fill as u8, fill));
        let mut out = iv.to_vec();
        out.extend(crypt::aes_cbc_raw(&key, &iv, &full, true));
        out
    }
}

/// A thing's text, its own texts locked.
fn closed_text(o: &old_obj::Obj, key: &Key, n: u32, g: u16, d: &mut Dice) -> Vec<u8> {
    use old_obj::Obj;
    let name = |n: &[u8]| {
        let mut s = vec![b'/'];
        for &b in n {
            if b <= b' ' || b >= 0x7F || b"#()<>[]{}/%".contains(&b) {
                s.extend(format!("#{:02x}", b).bytes());
            } else {
                s.push(b);
            }
        }
        s
    };
    match o {
        Obj::Null => b"null".to_vec(),
        Obj::Bool(b) => b.to_string().into_bytes(),
        Obj::Int(i) => i.to_string().into_bytes(),
        Obj::Real(r) => format!("{:.4}", r).into_bytes(),
        Obj::Name(b) => name(b),
        Obj::Str(b) => format!("<{}>", key.close(b, n, g, false, d).iter().map(|x| format!("{:02x}", x)).collect::<String>()).into_bytes(),
        Obj::Array(a) => {
            let mut s = vec![b'['];
            for x in a {
                s.extend(closed_text(x, key, n, g, d));
                s.push(b' ');
            }
            s.push(b']');
            s
        }
        Obj::Dict(p) | Obj::Stream(p, _) => {
            let mut s = b"<<".to_vec();
            for (k, v) in &p.0 {
                s.extend(name(k));
                s.push(b' ');
                s.extend(closed_text(v, key, n, g, d));
                s.push(b'\n');
            }
            s.extend(b">>");
            s
        }
        Obj::Ref(n, g) => format!("{} {} R", n, g).into_bytes(),
    }
}

/// A made-up file: how many numbers it has, and it.
fn made_up(d: &mut Dice) -> (String, u32, Vec<u8>) {
    use old_obj::{Dict, Lexer, Obj};
    let how = match d.below(12) {
        0 => How::Rc40,
        1 => How::Rc128,
        2 => How::Way4("Std", "Std"),
        3 => How::Way4(*d.pick(&["Identity", "Rc", "No", "Std"]), *d.pick(&["Identity", "Rc", "Std", "Gone"])),
        4 => How::Way5(5),
        5 => How::Way5(6),
        _ => How::No,
    };
    let id: Vec<u8> = (0..16).map(|_| d.next() as u8).collect();
    let key = if how == How::No { Key { how, key: Vec::new(), about: String::new() } } else { lock(how, &id, d) };
    // What it's made of: 1 the catalog, 2 the first bundle of pages, 3 what's said of it, 4 on the
    // pages, bundles, resources, streams and whatever else.
    let pages = 1 + d.below(12) as u32;
    let bundles = 1 + d.below(3) as u32;
    let mut things: std::collections::BTreeMap<u32, Obj> = Default::default();
    let read = |s: &str| Lexer::new(s.as_bytes(), 0).obj().unwrap_or(Obj::Null);
    let first_page = 4 + bundles;
    let others = first_page + pages * 2;
    things.insert(1, read("<</Type/Catalog/Pages 2 0 R/Lang(en)>>"));
    let boxes = |d: &mut Dice| match d.below(6) {
        0 => String::new(),
        1 => String::from("/MediaBox[0 0 612 792]"),
        2 => format!("/MediaBox[{} {} {}.5 {}]/CropBox[10 {} 9000 300.25]", d.below(50), d.below(50), 100 + d.below(900), 100 + d.below(900), d.below(90)),
        3 => String::from("/MediaBox[612 792 0 0]/CropBox[5 5 5.5 5.5]"),
        4 => format!("/MediaBox {} 0 R/Rotate {}", others, [90, -90, 180, 450, 0][d.below(5) as usize]),
        _ => String::from("/MediaBox[0 0 (a) 9]/CropBox[1 2 3]/Rotate 90.7"),
    };
    let bundle_kids: Vec<String> = (0..bundles).map(|b| format!("{} 0 R", 4 + b)).collect();
    let top = boxes(d);
    things.insert(2, read(&format!("<</Type/Pages/Kids[{} 2 0 R]/Count {}{}/Resources<</Font<</F1 {} 0 R>>>>>>", bundle_kids.join(" "), pages, top, others + 1)));
    let title = match d.below(6) {
        0 => String::new(),
        1 => String::from("/Title(A \\(plain\\) title)"),
        2 => String::from("/Title<FEFF0041D83DDE00D83D0042>"),
        3 => String::from("/Title<EFBBBF43616665CC81>"),
        4 => String::from("/Title(   )"),
        _ => format!("/Title {} 0 R", others + 2),
    };
    things.insert(3, read(&format!("<<{}/Producer(a test)>>", title)));
    for b in 0..bundles {
        let kids: Vec<String> = (0..pages).filter(|p| p % bundles == b).map(|p| format!("{} 0 R", first_page + p * 2)).collect();
        let more = boxes(d);
        things.insert(4 + b, read(&format!("<<{}/Parent 2 0 R/Kids[{}]/Count {}{}>>", ["/Type/Pages", "", "/Type/Pages/Resources null"][d.below(3) as usize], kids.join(" "), kids.len(), more)));
    }
    let stream = |d: &mut Dice, about: &str| {
        let n = d.below(3000) as usize;
        let plain: Vec<u8> = (0..n).map(|i| if d.below(4) == 0 { d.next() as u8 } else { b"0 0 m 10 20 l S "[i % 16] }).collect();
        let Obj::Dict(mut p) = read(&format!("<<{}>>", about)) else { return Obj::Null };
        if d.below(3) != 0 {
            p.set("Filter", Obj::Name(b"FlateDecode".to_vec()));
            return Obj::Stream(p, bravotest::flate::deflate_zlib(&plain));
        }
        Obj::Stream(p, plain)
    };
    // (A thing's number that isn't there.)
    let gone = 4990;
    for p in 0..pages {
        let n = first_page + p * 2;
        let more = boxes(d);
        let resources = match d.below(5) {
            0 => String::new(),
            1 => String::from("/Resources<</XObject<<>>>>"),
            2 => format!("/Resources<</ExtGState<</G0<</ca .5>>>>/Font<</F2 {} 0 R/F#203 {} 0 R>>/XObject<</X0 {} 0 R/X1 {} 0 R>>/ProcSet[/PDF/Text]>>", others + 1, others + 1, others + 3, others + 5),
            3 => format!("/Resources<</ExtGState {} 0 R/Font {} 0 R/XObject<</X0 {} 0 R>>>>", others + 4, others + 6, others + 3),
            _ => format!("/Resources {} 0 R", others + 1),
        };
        // One drawing, several, none; and what's there of them elsewhere.
        let drawn = match d.below(9) {
            0 => format!("[{} 0 R]", n + 1),
            1 => format!("[{} 0 R {} 0 R {} 0 R]", n + 1, gone, first_page + 1),
            2 => format!("{} 0 R", gone),
            3 => format!("{} 0 R", others + 3 + d.below(5) as u32),
            4 => String::from("(nothing)"),
            _ => format!("{} 0 R", n + 1),
        };
        // Links to other pages, to the lists of pages, to the file's top.
        let links = match d.below(4) {
            0 => format!("/Annots[<</Type/Annot/Subtype/Link/Dest[{} 0 R/Fit]/P {} 0 R/Up[2 0 R 1 0 R {} 0 R 4 0 R]>>]/Metadata {} 0 R", first_page + 2 * d.below(pages as u64) as u32, n, gone, others + 7),
            1 => format!("/StructParents {}/Group<</S/Transparency/Parent 1 0 R/Next {} 0 R>>/Metadata {} 0 R", p, first_page + 2 * d.below(pages as u64) as u32, others + 7),
            _ => String::new(),
        };
        things.insert(n, read(&format!("<<{}/Parent {} 0 R/Contents {}{}{}{}>>", ["/Type/Page", "/Type/Page", ""][d.below(3) as usize], 4 + p % bundles, drawn, more, resources, links)));
        things.insert(n + 1, stream(d, ""));
    }
    things.insert(others, read("[0 0 300 400]"));
    things.insert(others + 1, read(&format!("<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Name(caf\\351)/Known/caf#e9#20b#23/More[{} 0 R {} 0 R {} 0 R]>>", others + 4, others + 5, others + 6)));
    things.insert(others + 2, read("(A title elsewhere)"));
    let last = others + 3 + d.below(30) as u32;
    for n in others + 3..=last {
        let on = |k: u32| (others + 3 + (n - others - 3 + k) % 30).min(last);
        let o = match d.below(8) {
            0 => stream(d, &format!("/Type/XObject/Note(one)/Resources<</XObject<</A {} 0 R/B {} 0 R>>>>", on(1), on(4))),
            1 => stream(d, "/Type/Metadata/Filter/Crypt"),
            2 => read(&format!("<</A {} 0 R/B[{} 0 R {} 0 R]/Page {} 0 R>>", on(2), on(1), on(5), first_page)),
            3 => read(&format!("[{} 0 R {} 0 R {} 0 R]", first_page + 1, on(3), gone)),
            _ => {
                let t = some_text(d, 1);
                read(&t)
            }
        };
        things.insert(n, o);
    }
    let lock_at = last + 1;
    let mut end = last + 1;
    // Laid out: how, and what's packed in streams.
    let kind = d.below(6);
    let as_stream = kind == 3 || kind == 4;
    let crooked = kind == 1;
    // (Both kinds of table, for old programs and new: what's packed only in the stream.)
    let both = kind == 5;
    let mut out = format!("{}%PDF-1.{}\n%\u{e2}\u{e3}\n", ["", "junk before it\n"][(d.below(8) == 0) as usize], d.below(8)).into_bytes();
    let mut at: std::collections::BTreeMap<u32, (u32, usize)> = Default::default();
    let generation = |n: u32| if n % 17 == 16 && !as_stream && !both { 1u16 } else { 0 };
    // Lengths said elsewhere: things of their own, numbered from here on.
    let elsewhere = 5000u32;
    let mut packed: Vec<u32> = Vec::new();
    let one = |out: &mut Vec<u8>, at: &mut std::collections::BTreeMap<u32, (u32, usize)>, n: u32, o: &Obj, d: &mut Dice, locked: bool| {
        let g = generation(n);
        let mut after = None;
        at.insert(n, (1, out.len()));
        out.extend(format!("{} {} obj{}", n, g, ["\n", " ", "\r\n"][d.below(3) as usize]).bytes());
        let none = Key { how: How::No, key: Vec::new(), about: String::new() };
        let key = if locked { &key } else { &none };
        if let Obj::Stream(p, data) = o {
            let mut p: Dict = p.clone();
            let bare = p.is("Type", "XRef") || matches!(p.get("Filter"), Some(Obj::Name(f)) if f == b"Crypt");
            let data = if bare { data.clone() } else { key.close(data, n, g, true, d) };
            p.set("Length", Obj::Int(data.len() as i64 + [0, 0, 0, 0, 0, 0, 0, -3, 1000][d.below(9) as usize]));
            if n < elsewhere && d.below(5) == 0 {
                // (By a thing that's another's length, or needs its own.)
                p.set("Length", Obj::Ref(if d.below(6) == 0 { 1 + d.below(n as u64 + 8) as u32 } else { elsewhere + n }, 0));
                after = Some((elsewhere + n, data.len()));
            }
            out.extend(closed_text(&Obj::Dict(p), key, n, g, d));
            out.extend(["\nstream\n", "stream\r\n", "\nstream\n"][d.below(3) as usize].bytes());
            out.extend(&data);
            out.extend(["\nendstream", "endstream", "\r\nendstream"][d.below(3) as usize].bytes());
        } else {
            out.extend(closed_text(o, key, n, g, d));
        }
        out.extend(["\nendobj\n", " endobj ", "\r\nendobj\r\n"][d.below(3) as usize].bytes());
        if let Some((n, long)) = after {
            at.insert(n, (1, out.len()));
            out.extend(format!("{} 0 obj {} endobj\n", n, long).bytes());
        }
    };
    let to_pack = as_stream && d.below(5) != 0 || both;
    for (n, o) in &things {
        if to_pack && !matches!(o, Obj::Stream(..)) && d.below(4) != 0 {
            packed.push(*n);
        } else if d.below(40) != 0 {
            one(&mut out, &mut at, *n, o, d, true);
        }
    }
    if how != How::No {
        end = lock_at + 1;
        let o = read(&key.about);
        one(&mut out, &mut at, lock_at, &o, d, false);
    }
    // Things packed in streams, some dozens to each.
    for some in packed.chunks(20) {
        let (mut heads, mut body) = (String::new(), Vec::new());
        let none = Key { how: How::No, key: Vec::new(), about: String::new() };
        for (k, n) in some.iter().enumerate() {
            heads += &format!("{} {} ", n, body.len());
            body.extend(closed_text(&things[n], &none, 0, 0, d));
            body.push(b' ');
            at.insert(*n, (2, (end as usize) << 16 | k));
        }
        let mut all = heads.clone().into_bytes();
        all.extend(&body);
        let mut p = Dict::default();
        p.set("Type", Obj::Name(b"ObjStm".to_vec()));
        p.set("N", Obj::Int(some.len() as i64));
        p.set("First", Obj::Int(heads.len() as i64));
        let o = if d.below(4) != 0 {
            p.set("Filter", Obj::Name(b"FlateDecode".to_vec()));
            Obj::Stream(p, bravotest::flate::deflate_zlib(&all))
        } else {
            Obj::Stream(p, all)
        };
        one(&mut out, &mut at, end, &o, d, true);
        end += 1;
    }
    let root = if d.below(12) == 0 { "" } else { "/Root 1 0 R" };
    let says = format!("{}/Info 3 0 R/ID[<{}><00>]{}", root, id.iter().map(|x| format!("{:02x}", x)).collect::<String>(), if how == How::No { String::new() } else { format!("/Encrypt {} 0 R", lock_at) });
    let lines = |out: &mut Vec<u8>, at: &std::collections::BTreeMap<u32, (u32, usize)>, numbers: &[u32], d: &mut Dice| {
        // Stretches of numbers in a row.
        let mut k = 0;
        while k < numbers.len() {
            let mut z = k + 1;
            while z < numbers.len() && numbers[z] == numbers[z - 1] + 1 {
                z += 1;
            }
            out.extend(format!("{} {}{}", numbers[k], z - k, ["\n", " \n", "\r\n"][d.below(3) as usize]).bytes());
            let ending = if crooked { ["\n", " % a note\n", "  \r\n"][d.below(3) as usize] } else { [" \n", "\r\n", " \r"][d.below(3) as usize] };
            for n in &numbers[k..z] {
                let (kind, place) = at.get(n).copied().unwrap_or((0, 0));
                if kind == 1 {
                    out.extend(format!("{:010} {:05} n{}", place, n % 17 / 16, ending).bytes());
                } else {
                    // (The next one that's gone, as writers have it.)
                    out.extend(format!("{:010} 65535 f{}", if n % 3 == 0 { 0 } else { n * 7 + 20 }, ending).bytes());
                }
            }
            k = z;
        }
    };
    let mut prev: Option<usize> = None;
    let mut size = end;
    if as_stream {
        // A table as a stream, its columns as wide as they need or wider.
        for turn in 0..1 + d.below(2) as u32 {
            let mut p = Dict::default();
            let here = end + turn;
            size = here + 1;
            if turn == 1 {
                // (Written to again: one thing anew.)
                let n = 1 + d.below(last as u64) as u32;
                let t = some_text(d, 2);
                one(&mut out, &mut at, n, &read(&t), d, true);
            }
            let place = out.len();
            at.insert(here, (1, place));
            let wide = [d.below(2) as usize, 3 + d.below(3) as usize, 2 + d.below(2) as usize];
            let numbers: Vec<u32> = if d.below(3) == 0 { (0..size).collect() } else { at.keys().copied().collect() };
            let mut rows = Vec::new();
            let mut index = Vec::new();
            let row = wide.iter().sum::<usize>();
            for n in &numbers {
                match index.last_mut() {
                    Some((a, m)) if *a + *m == *n => *m += 1,
                    _ => index.push((*n, 1u32)),
                }
                let (kind, v) = at.get(n).copied().unwrap_or((0, 0));
                // (As which of them it is there is said wrongly now and then: its number is there too.)
                let (a, b) = if kind == 2 { (v >> 16, (v & 0xFFFF) + (n % 11 == 5) as usize) } else { (v, 0) };
                let kind = if wide[0] == 0 && kind != 1 { 1 } else { kind };
                let a = if wide[0] == 0 && kind == 1 && at.get(n).map(|x| x.0) != Some(1) { 0 } else { a };
                rows.extend(&(kind as u64).to_be_bytes()[8 - wide[0]..]);
                rows.extend(&(a as u64).to_be_bytes()[8 - wide[1]..]);
                rows.extend(&(b as u64).to_be_bytes()[8 - wide[2]..]);
            }
            p.set("Type", Obj::Name(b"XRef".to_vec()));
            p.set("Size", Obj::Int(size as i64));
            p.set("W", Obj::Array(wide.iter().map(|w| Obj::Int(*w as i64)).collect()));
            if index.len() != 1 || index[0].0 != 0 || d.below(2) == 0 {
                p.set("Index", Obj::Array(index.iter().flat_map(|(a, m)| [Obj::Int(*a as i64), Obj::Int(*m as i64)]).collect()));
            }
            if let Obj::Dict(more) = read(&format!("<<{}>>", says)) {
                p.0.extend(more.0);
            }
            if let Some(was) = prev {
                p.set("Prev", Obj::Int(if d.below(6) == 0 { place } else { was } as i64));
            }
            let data = match d.below(3) {
                0 => rows,
                1 => {
                    p.set("Filter", Obj::Name(b"FlateDecode".to_vec()));
                    bravotest::flate::deflate_zlib(&rows)
                }
                _ => {
                    // (Each row less the one above, as most writers have it.)
                    p.set("Filter", Obj::Array(vec![Obj::Name(b"FlateDecode".to_vec())]));
                    p.set("DecodeParms", read(&format!("[<</Predictor 12/Columns {}>>]", row)));
                    let mut up = Vec::new();
                    let mut above = vec![0u8; row];
                    for r in rows.chunks(row) {
                        up.push(2);
                        up.extend(r.iter().zip(&above).map(|(x, y)| x.wrapping_sub(*y)));
                        above = r.to_vec();
                    }
                    bravotest::flate::deflate_zlib(&up)
                }
            };
            one(&mut out, &mut at, here, &Obj::Stream(p, data), d, false);
            prev = Some(place);
        }
    } else {
        let turns = 1 + d.below(3) as u32;
        // The other table, of what's packed: three numbers of 1, 3 and 2 bytes.
        let mut beside = String::new();
        if both {
            let mut p = Dict::default();
            let mut rows = Vec::new();
            let mut index = Vec::new();
            for (n, (kind, v)) in at.iter().filter(|x| x.1 .0 == 2) {
                index.extend([Obj::Int(*n as i64), Obj::Int(1)]);
                rows.push(*kind as u8);
                rows.extend(&((v >> 16) as u32).to_be_bytes()[1..]);
                rows.extend((*v as u16).to_be_bytes());
            }
            p.set("Type", Obj::Name(b"XRef".to_vec()));
            p.set("W", Obj::Array(vec![Obj::Int(1), Obj::Int(3), Obj::Int(2)]));
            p.set("Index", Obj::Array(index));
            beside = format!("/XRefStm {}", out.len());
            let n = end;
            one(&mut out, &mut at, n, &Obj::Stream(p, rows), d, false);
            end += 1;
            size = end;
        }
        for turn in 0..turns {
            let mut numbers: Vec<u32> = (0..end).filter(|n| *n == 0 || d.below(30) != 0 || at.contains_key(n)).chain(at.keys().copied().filter(|n| *n >= end)).collect();
            if turn > 0 {
                let n = 1 + d.below(last as u64) as u32;
                let t = some_text(d, 2);
                one(&mut out, &mut at, n, &read(&t), d, true);
                numbers = vec![n];
            }
            let place = out.len();
            out.extend(b"xref\n");
            lines(&mut out, &at, &numbers, d);
            let was = prev.map(|p| if d.below(6) == 0 { place } else { p });
            out.extend(format!("trailer\n<</Size {}{}{}{}>>\n", size, says, if turn == 0 { &beside } else { "" }, was.map_or(String::new(), |p| format!("/Prev {}", p))).bytes());
            prev = Some(place);
        }
    }
    out.extend(format!("startxref\n{}\n%%EOF\n", prev.unwrap_or(0) + [0, 0, 0, 0, 0, 0, 0, 0, 0, 5][d.below(10) as usize]).bytes());
    let what = format!("{}{}, {:?}", ["a table of lines", "a table of crooked lines", "a table of lines", "a table as a stream", "a table as a stream", "both kinds of table"][kind as usize], if to_pack { " and things packed" } else { "" }, how);
    // (Its things, a few past them; and those lengths.)
    (what, size + 3, out)
}

// ---- saving ---------------------------------------------------------------------------------------------

/// Files saved from pages of others, photos and what's added, both ways: every byte the same.
fn saving(files: &[(String, u32, Vec<u8>)]) -> Result<(usize, usize), String> {
    use crate::pdf_new::edit as ne;
    use crate::reference::pdf::edit as oe;
    let mut d = Dice(0x5a7e);
    let (mut saved, mut bytes) = (0, 0);
    // The added things, alone and with odd numbers.
    let some_number = |d: &mut Dice| match d.below(6) {
        0 => [0.0f32, -0.0, 0.0004, 0.0005, 0.9995, -0.0001, 1e-9, 123456.79, 8388608.0, -612.0005, 99999.9995][d.below(11) as usize],
        _ => (d.below(800_000) as f32 - 50_000.0) / [1.0f32, 10.0, 1000.0, 997.0][d.below(4) as usize],
    };
    let some_words = |d: &mut Dice| -> String { (0..d.below(4)).map(|_| *d.pick(&["Signed (me)", "caf\u{e9} \u{20ac}5", "back\\slash", "two\nlines", "\u{201c}quoted\u{201d} \u{2014} so", "\u{65e5}\u{672c} \u{1f600}", "", " \t tab", "\u{0}\u{7f}\u{80}\u{a0}\u{ff}\u{100}\u{178}"])).collect::<Vec<_>>().join(" ") };
    let added = |d: &mut Dice| -> (Vec<oe::Overlay>, Vec<ne::Overlay>) {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for _ in 0..d.below(4) {
            let color = d.below(1 << 24) as u32;
            match d.below(3) {
                0 => {
                    let (x, y, size, text) = (some_number(d), some_number(d), 6.0 + d.below(400) as f32 / 7.0, some_words(d));
                    a.push(oe::Overlay::Text { x, y, size, color, text: text.clone() });
                    b.push(ne::Overlay::Text { x, y, size, color, text });
                }
                1 => {
                    let strokes: Vec<Vec<(f32, f32)>> = (0..d.below(4)).map(|_| (0..d.below(9)).map(|_| (some_number(d), some_number(d))).collect()).collect();
                    let width = d.below(90) as f32 / 9.0;
                    a.push(oe::Overlay::Ink { strokes: strokes.clone(), width, color });
                    b.push(ne::Overlay::Ink { strokes, width, color });
                }
                _ => {
                    let (x0, y0, x1, y1) = (some_number(d), some_number(d), some_number(d), some_number(d));
                    a.push(oe::Overlay::Highlight { x0, y0, x1, y1, color });
                    b.push(ne::Overlay::Highlight { x0, y0, x1, y1, color });
                }
            }
        }
        (a, b)
    };
    for k in 0..400 {
        let (a, b) = added(&mut d);
        let (was, is) = (oe::overlay_content(&a), ne::overlay_content(&b));
        if was != is {
            let line = was.lines().zip(is.lines()).find(|(x, y)| x != y);
            return Err(format!("things added {}: {:?} written as {:?}", k, a, line));
        }
    }
    let photo = |d: &mut Dice| -> (oe::Photo, ne::Photo) {
        let (w, h) = (1 + d.below(60) as usize, 1 + d.below(60) as usize);
        let n = if d.below(2) == 0 { 500 } else { w * h * 3 };
        let px: Vec<u8> = (0..n).map(|i| (i / 5) as u8).collect();
        if n == 500 {
            let (w, h, gray) = (w * 50, h * 50, d.below(2) == 0);
            (oe::Photo::Jpeg { data: px.clone(), w, h, gray }, ne::Photo::Jpeg { data: px, w, h, gray })
        } else {
            (oe::Photo::Rgb { px: px.clone(), w, h }, ne::Photo::Rgb { px, w, h })
        }
    };
    for round in 0..files.len() * 2 {
        // One file, or pages of two of them.
        let some: Vec<&(String, u32, Vec<u8>)> = (0..1 + d.below(2)).map(|k| if k == 0 { &files[round % files.len()] } else { d.pick(files) }).filter(|f| f.2.len() < 3_000_000).collect();
        let opened: Vec<(old::PdfFile, new::PdfFile)> = some.iter().filter_map(|f| Some((std::panic::catch_unwind(|| old::PdfFile::open(f.2.clone())).ok()?.ok()?, new::PdfFile::open(f.2.clone()).ok()?))).collect();
        let photos: Vec<_> = (0..d.below(3)).map(|_| photo(&mut d)).collect();
        if opened.is_empty() && photos.is_empty() {
            continue;
        }
        let sheets: Vec<(usize, usize, i32, Vec<oe::Overlay>, Vec<ne::Overlay>)> = (0..1 + d.below(6))
            .map(|_| {
                let which = d.below((opened.len() + photos.len()) as u64) as usize;
                let page = if which < opened.len() { d.below(opened[which].0.pages.len() as u64) as usize } else { 0 };
                let (a, b) = added(&mut d);
                (which, page, [0, 0, 90, 180, 270, -90][d.below(6) as usize], a, b)
            })
            .collect();
        let title = [None, Some("A title"), Some("Caf\u{e9} \u{1f600} (2)"), Some("")][d.below(4) as usize];
        let olds: Vec<oe::OutPage> = sheets.iter().map(|s| oe::OutPage { src: if s.0 < opened.len() { oe::PageSrc::Pdf { file: &opened[s.0].0, index: s.1 } } else { oe::PageSrc::Photo(&photos[s.0 - opened.len()].0) }, rotate: s.2, overlays: &s.3 }).collect();
        let news: Vec<ne::OutPage> = sheets.iter().map(|s| ne::OutPage { src: if s.0 < opened.len() { ne::PageSrc::Pdf { file: &opened[s.0].1, index: s.1 } } else { ne::PageSrc::Photo(&photos[s.0 - opened.len()].1) }, rotate: s.2, overlays: &s.4 }).collect();
        let Ok(was) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| oe::save(&olds, title))) else { continue };
        crate::host_parts::stops_taken();
        let is = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ne::save(&news, title))).map_err(|_| format!("saving {}: the new one panicked", round))?;
        if let Some(why) = crate::host_parts::stops_taken().first() {
            return Err(format!("saving {} (pages of {:?}): the program in Bravo stopped: {}", round, some.iter().map(|f| &f.0).collect::<Vec<_>>(), why));
        }
        if was != is {
            let at = was.iter().zip(&is).position(|(a, b)| a != b).unwrap_or(was.len().min(is.len()));
            let near = |b: &[u8]| String::from_utf8_lossy(&b[at.saturating_sub(120).min(b.len())..(at + 120).min(b.len())]).into_owned();
            return Err(format!("saving {} (pages of {:?}): {} bytes by the Rust and {} by Bravo, first different at {}\nRust:  {:?}\nBravo: {:?}", round, some.iter().map(|f| &f.0).collect::<Vec<_>>(), was.len(), is.len(), at, near(&was), near(&is)));
        }
        // And it opens again, with as many pages.
        if new::PdfFile::open(is).map(|f| f.pages.len()) != Ok(sheets.len()) {
            return Err(format!("saving {}: what was saved doesn't open with its {} pages", round, sheets.len()));
        }
        // With a blank sheet put among them (a page of its own kind since 29 December 2026:
        // the Rust never wrote one, so there's nothing to hold it to but what it must be): it
        // opens again with one page more, that page a Letter sheet lying as it was asked to,
        // with no picture on it, turned as asked.
        let at = d.below(sheets.len() as u64 + 1) as usize;
        let (on_its_side, turned) = (d.below(2) == 0, [0, 90, 180, 270][d.below(4) as usize]);
        let (_, over) = added(&mut d);
        let mut with: Vec<ne::OutPage> = sheets.iter().map(|s| ne::OutPage { src: if s.0 < opened.len() { ne::PageSrc::Pdf { file: &opened[s.0].1, index: s.1 } } else { ne::PageSrc::Photo(&photos[s.0 - opened.len()].1) }, rotate: s.2, overlays: &s.4 }).collect();
        with.insert(at, ne::OutPage { src: ne::PageSrc::Blank { on_its_side }, rotate: turned, overlays: &over });
        let is = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ne::save(&with, title))).map_err(|_| format!("saving {} with a blank sheet: it panicked", round))?;
        if let Some(why) = crate::host_parts::stops_taken().first() {
            return Err(format!("saving {} with a blank sheet: the program in Bravo stopped: {}", round, why));
        }
        let again = new::PdfFile::open(is).map_err(|e| format!("saving {} with a blank sheet: what was saved doesn't open: {}", round, e))?;
        let wanted = if on_its_side { [0.0, 0.0, 792.0, 612.0] } else { [0.0, 0.0, 612.0, 792.0] };
        match again.pages.get(at) {
            Some(p) if again.pages.len() == sheets.len() + 1 && p.media == wanted && p.rotate == turned && p.resources.get("XObject").is_none() => {}
            p => return Err(format!("saving {} with a blank sheet as page {} of {}: it came back as {} pages, that one {:?}", round, at + 1, sheets.len() + 1, again.pages.len(), p.map(|p| (p.media, p.rotate, p.resources.get("XObject").is_some())))),
        }
        saved += 1;
        bytes += was.len();
    }
    Ok((saved, bytes))
}

/// (`rounds`: how many files are made up; `PDF_ROUNDS` says otherwise.)
pub fn exact(score: &mut Score, rounds: usize) {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf");
    for p in ["things", "unpack", "locks", "document", "save", "pagewords", "func", "pdf"] {
        crate::six::part(score, &folder, p);
    }
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let first_only = std::env::var_os("PDF_FIRST").is_some();
    let folder = std::env::var_os("BRAVO_PARTS").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf"), std::path::PathBuf::from);
    crate::host_parts::given("pieces", PIECES, &folder);
    let done = std::panic::catch_unwind(pieces).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    let read = std::panic::catch_unwind(things).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    let said = std::panic::catch_unwind(page_words).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    // The files here, then made-up ones, each damaged many times.
    let home = std::env::var("HOME").unwrap_or_default();
    let mut files: Vec<(String, u32, Vec<u8>)> = Vec::new();
    for folder in ["/usr/share/cups/data".into(), "/usr/share/doc/shared-mime-info".into(), "/usr/share/userguide".into(), format!("{home}/.cache/theos-fonts-test"), format!("{home}/.cache/theos-test/edittest-out-1217"), format!("{home}/.cache/theos-test/docslib/Documents"), format!("{home}/.cache/theos-test/pdfs")] {
        let mut here: Vec<_> = std::fs::read_dir(&folder).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect()).unwrap_or_default();
        here.sort();
        // (`PDF_OWN=0`: only made-up ones.)
        if std::env::var("PDF_OWN").is_ok_and(|v| v == "0") {
            here.clear();
        }
        for p in here {
            if let Ok(b) = std::fs::read(&p) {
                files.push((p.file_name().unwrap().to_string_lossy().into_owned(), 20_000, b));
            }
        }
    }
    let own = files.len();
    let mut d = Dice(0x9df_9df);
    let rounds = std::env::var("PDF_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(rounds);
    for k in 0..rounds {
        files.push(made_up(&mut d));
        // (`PDF_MADE=<folder>`: each written there, for another reader to open.)
        if let Ok(folder) = std::env::var("PDF_MADE") {
            let _ = std::fs::write(format!("{}/made-{}.pdf", folder, k), &files[files.len() - 1].2);
        }
    }
    let mut wrong: Vec<String> = Vec::new();
    let (mut whole, mut hurt, mut compared, mut stopped) = (0, 0, 0, 0);
    let (mut opened, mut locked) = (0usize, 0usize);
    let mut stops: std::collections::BTreeMap<String, usize> = Default::default();
    for (k, (name, most, data)) in files.iter().enumerate() {
        if first_only && !wrong.is_empty() {
            break;
        }
        let name = format!("file {} ({})", k, name);
        match same_file(data, *most) {
            Ok((n, bad)) => {
                whole += 1;
                compared += n;
                opened += (n > 1) as usize;
                locked += (n > 1 && name.contains("Way") || name.contains("Rc")) as usize;
                wrong.extend(bad.map(|b| format!("{}: {}", name, b)));
            }
            Err(why) => {
                stopped += 1;
                *stops.entry(why.chars().take(60).collect()).or_default() += 1;
            }
        }
        // Damaged: a few bytes others, some of it gone, or its end cut off. (Not the biggest.)
        if data.len() > 2_000_000 {
            continue;
        }
        for _ in 0..if k < own { 30 } else { 12 } {
            if first_only && !wrong.is_empty() {
                break;
            }
            let mut b = data.clone();
            for _ in 0..1 + d.below(4) {
                match d.below(8) {
                    0 => b.truncate(d.below(b.len() as u64 + 1) as usize),
                    1 => {
                        let a = d.below(b.len() as u64 + 1) as usize;
                        let z = (a + d.below(200) as usize).min(b.len());
                        b.drain(a..z);
                    }
                    _ if !b.is_empty() => {
                        // (Near the end as often as not: the table's there.)
                        let far = if d.below(2) == 0 { b.len() } else { b.len().min(3000) };
                        let at = b.len() - 1 - d.below(far as u64) as usize;
                        b[at] = if d.below(2) == 0 { *d.pick(b"0123456789 /<>[]()nfR\n") } else { d.next() as u8 };
                    }
                    _ => {}
                }
            }
            hurt += 1;
            match same_file(&b, (*most).min(600)) {
                Ok((n, bad)) => {
                    compared += n;
                    if let Some(e) = bad {
                        if let Ok(keep) = std::env::var("PDF_KEEP") {
                            let _ = std::fs::write(format!("{}/wrong-{}.pdf", keep, wrong.len()), &b);
                        }
                        wrong.push(format!("{}, damaged ({}): {}", name, hurt, e));
                    }
                }
                Err(why) => {
                    stopped += 1;
                    *stops.entry(why.chars().take(60).collect()).or_default() += 1;
                }
            }
        }
    }
    let kept = std::panic::catch_unwind(|| saving(&files)).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    score.check(&format!("pdf: MD5, SHA-256, SHA-384, SHA-512, RC4, AES and streams' packings are the Rust's ({} times)", done.as_ref().unwrap_or(&0)), done.is_ok(), || done.clone().err().unwrap_or_default());
    score.check(&format!("pdf: things of every kind read from text as the Rust read them ({} of them)", read.as_ref().unwrap_or(&0)), read.is_ok(), || read.clone().err().unwrap_or_default());
    score.check(&format!("pdf: the words on pages are read as they should be ({} made-up pages: every way words are shown, every way a font says its letters, the order lines are read in)", said.as_ref().unwrap_or(&0)), said.is_ok(), || said.clone().err().unwrap_or_default());
    score.check(
        &format!("pdf: {} files ({} of this computer's own; {} opened, {} of them locked) and the same damaged {} times: what's in each, its pages and what it says of itself are the Rust's ({} things; the Rust stopped the program {} times)", whole, own, opened, locked, hurt, compared, stopped),
        wrong.is_empty(),
        || format!("{} otherwise\n{}", wrong.len(), wrong.iter().take(6).cloned().collect::<Vec<_>>().join("\n")),
    );
    let (n, b) = kept.clone().unwrap_or((0, 0));
    score.check(&format!("pdf: files saved from pages of others, photos and what's added on top are the Rust's to the byte ({} of them, {} KB), and open again; each saved once more with a blank sheet among its pages opens with that sheet as it was asked for", n, b / 1024), kept.is_ok(), || kept.clone().err().unwrap_or_default());
    // (Colour functions, made up and in the files here: `func.bravo`.)
    functions_checked(score, rounds.min(200), &files);
    if !stops.is_empty() {
        println!("      where the Rust stopped: {}", stops.iter().map(|(w, n)| format!("{} ({})", w, n)).collect::<Vec<_>>().join("; "));
    }
}

/// How long opening and reading take, each way.
// ---- the words on pages ----------------------------------------------------------------------------

/// A PDF made of these things in order (the first is its catalogue).
fn made_pdf(things: &[String]) -> Vec<u8> {
    let mut out = Vec::from(&b"%PDF-1.4\n"[..]);
    let mut at = Vec::new();
    for (k, t) in things.iter().enumerate() {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", k + 1, t).as_bytes());
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", things.len() + 1).as_bytes());
    for a in at {
        out.extend_from_slice(format!("{:010} 00000 n \n", a).as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", things.len() + 1, table).as_bytes());
    out
}

fn made_stream(about: &str, body: &str) -> String {
    format!("<< {} /Length {} >>\nstream\n{}\nendstream", about, body.len(), body)
}

/// A file of one page with this drawing. Its fonts: F1, every letter half as wide as it's
/// tall, its codes the letters they usually are; F2, codes of two bytes with a table of its
/// own saying which letters they are; F3, four codes named by the letters' names; F4, two
/// bytes a code and nothing said of which letters. And a drawing kept apart, Fm1, which shows
/// words 300 to the right of where it says.
fn page_of(drawing: &str) -> Vec<u8> {
    let widths = vec!["500"; 95].join(" ");
    made_pdf(&[
        String::from("<< /Type /Catalog /Pages 2 0 R >>"),
        String::from("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        String::from("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 9 0 R /F4 10 0 R >> /XObject << /Fm1 11 0 R >> >> >>"),
        made_stream("", drawing),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>", widths),
        String::from("<< /Type /Font /Subtype /Type0 /BaseFont /Made /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 8 0 R >>"),
        String::from("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Made /DW 600 /W [3 [500 500] 10 12 700] >>"),
        made_stream("", "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n2 beginbfchar <0003> <0048> <0004> <00E9> endbfchar\n2 beginbfrange <000A> <000C> <0061> <0010> <0011> [<00660069> <D83DDE00>] endbfrange\nendcmap"),
        String::from("<< /Type /Font /Subtype /Type1 /BaseFont /Named /FirstChar 65 /Widths [500 500 500 500] /Encoding << /Type /Encoding /Differences [65 /fi /eacute /uni20AC /a.sc] >> >>"),
        String::from("<< /Type /Font /Subtype /Type0 /BaseFont /Untold /Encoding /Identity-H /DescendantFonts [7 0 R] >>"),
        made_stream("/Type /XObject /Subtype /Form /BBox [0 0 200 600] /Matrix [1 0 0 1 300 0] /Resources << /Font << /F1 5 0 R >> >>", "BT /F1 12 Tf 10 500 Td (In a form) Tj ET"),
    ])
}

/// What the pages of made-up files say (`pagewords.bravo`): each way words are shown and
/// each way a font says its letters, and the order lines are read in.
fn page_words() -> Result<usize, String> {
    let left: String = (1..=6).map(|k| format!("BT /F1 12 Tf 72 {} Td (Left line {}) Tj ET\n", 714 - 14 * k, k)).collect();
    let right: String = (1..=6).map(|k| format!("BT /F1 12 Tf 320 {} Td (Right line {}) Tj ET\n", 714 - 14 * k, k)).collect();
    let cases: Vec<(&str, String, &str)> = vec![
        ("words one after another, and a line under them", String::from("BT /F1 12 Tf 72 720 Td (Hello) Tj ( world) Tj 0 -14 Td (Second line) Tj ET"), "page\t1\n120\t720\t1380\tHello world\n120\t720\t1380\tSecond line"),
        ("a gap inside a row of words is a space, a nudge isn't", String::from("BT /F1 12 Tf 72 720 Td [(Ap) -20 (ple) -300 (pie)] TJ ET"), "page\t1\n120\t720\t1238\tApple pie"),
        ("runs side by side: a space where there's room for one", String::from("BT /F1 12 Tf 72 720 Td (Butter) Tj ET BT /F1 12 Tf 108 720 Td (milk) Tj ET BT /F1 12 Tf 140 720 Td (eggs) Tj ET"), "page\t1\n120\t720\t1640\tButtermilk eggs"),
        ("a font's own table of letters, codes of two bytes", String::from("BT /F2 10 Tf 100 600 Td <00030004000A000B000C00100011> Tj ET"), "page\t1\n100\t1000\t1430\tH\u{e9}abcfi\u{1F600}"),
        ("letters by their names", String::from("BT /F3 12 Tf 72 720 Td (ABCD) Tj ET"), "page\t1\n120\t720\t960\tfi\u{e9}\u{20ac}a"),
        ("letters the drawing says are to be read as others", String::from("BT /F1 12 Tf 72 720 Td /Span << /ActualText (fl) >> BDC (X) Tj EMC (our) Tj ET"), "page\t1\n120\t720\t960\tflour"),
        ("a drawing kept apart, moved to where it's shown", String::from("/Fm1 Do"), "page\t1\n120\t3100\t3640\tIn a form"),
        ("a heading drawn after what's under it comes first", String::from("BT /F1 12 Tf 72 600 Td (Body one) Tj 0 -14 Td (Body two) Tj ET BT /F1 12 Tf 72 640 Td (Heading) Tj ET"), "page\t1\n120\t720\t1140\tHeading\n\n120\t720\t1200\tBody one\n120\t720\t1200\tBody two"),
        ("columns are read one at a time, a late heading put over its own", format!("{}{}BT /F1 12 Tf 72 730 Td (Left heading) Tj ET", left, right), "page\t1\n120\t720\t1440\tLeft heading\n\n120\t720\t1380\tLeft line 1\n120\t720\t1380\tLeft line 2\n120\t720\t1380\tLeft line 3\n120\t720\t1380\tLeft line 4\n120\t720\t1380\tLeft line 5\n120\t720\t1380\tLeft line 6\n\n120\t3200\t3920\tRight line 1\n120\t3200\t3920\tRight line 2\n120\t3200\t3920\tRight line 3\n120\t3200\t3920\tRight line 4\n120\t3200\t3920\tRight line 5\n120\t3200\t3920\tRight line 6"),
        ("a picture written into the drawing is passed over", String::from("BI /W 2 /H 2 /BPC 8 /CS /G ID aEIb (not words) Tj\nEI\nBT /F1 12 Tf 72 720 Td (After it) Tj ET"), "page\t1\n120\t720\t1200\tAfter it"),
        ("words up the side of the page are left", String::from("BT /F1 12 Tf 0 1 -1 0 100 100 Tm (Up the side) Tj ET BT /F1 12 Tf 72 720 Td (Along) Tj ET"), "page\t1\n120\t720\t1020\tAlong"),
        ("a new line and its words in one, with room set between letters", String::from("BT /F1 12 Tf 14 TL 72 500 Td (One) Tj (Two) ' 2 1 (Three) \" ET"), "page\t1\n120\t720\t900\tOne\n120\t720\t900\tTwo\n120\t720\t1070\tThree"),
        ("a font that doesn't say its letters shows none", String::from("BT /F4 12 Tf 72 720 Td <00030004> Tj ET BT /F1 12 Tf 72 700 Td (Told) Tj ET"), "page\t1\n120\t720\t960\tTold"),
        ("the drawing's measure and the words' together", String::from("q 2 0 0 2 10 20 cm BT /F1 6 Tf 1 0 0 1 30 300 Tm (Twice) Tj ET Q"), "page\t1\n120\t700\t1000\tTwice"),
    ];
    let mut tried = 0;
    for (what, drawing, want) in cases {
        let v = ask_values("pieces", "lines_of_file", vec![bytes(&page_of(&drawing))]).ok_or(format!("{}: the program stopped", what))?;
        let (lines, problem) = (v.field(0).map_or("", Value::text), v.field(1).map_or("", Value::text));
        if !problem.is_empty() || lines != want {
            return Err(format!("{}:\nwanted: {:?}\ngot:    {:?} {}", what, want, lines, problem));
        }
        tried += 1;
    }
    Ok(tried)
}

/// `bravotest pdf words`: only what the made-up pages say (`page_words`).
pub fn words_only(score: &mut Score) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf");
    crate::host_parts::given("pieces", PIECES, &folder);
    let said = page_words();
    score.check(&format!("pdf: the words on pages are read as they should be ({} made-up pages)", said.as_ref().unwrap_or(&0)), said.is_ok(), || said.clone().err().unwrap_or_default());
}

/// `bravotest pdf-words FILE...`: what each file's pages say (`src/pdf/pagewords.bravo`), a
/// line for each line of words as the program gives them; `PDF_WORDS_PLAIN=1`: the words
/// only, to hold against another reader's.
pub fn words(paths: &[String]) -> i32 {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf");
    crate::host_parts::given("pieces", PIECES, &folder);
    let plain = std::env::var_os("PDF_WORDS_PLAIN").is_some();
    let mut bad = 0;
    for p in paths {
        let Ok(data) = std::fs::read(p) else {
            eprintln!("{}: it can't be read", p);
            bad += 1;
            continue;
        };
        let t = std::time::Instant::now();
        // (`PDF_WORDS_RUNS=1`: the runs of words as they're shown, before they're made lines.)
        let function = if std::env::var_os("PDF_WORDS_RUNS").is_some() { "runs_of_file" } else { "lines_of_file" };
        let Some(v) = ask_values("pieces", function, vec![bytes(&data)]) else {
            eprintln!("{}: the program stopped", p);
            bad += 1;
            continue;
        };
        let (lines, problem) = (v.field(0).map_or("", Value::text), v.field(1).map_or("", Value::text));
        if !problem.is_empty() {
            eprintln!("{}: {}", p, problem);
            bad += 1;
            continue;
        }
        eprintln!("{}: {} lines in {:.1} ms", p, lines.lines().count(), t.elapsed().as_secs_f64() * 1000.0);
        for l in lines.lines() {
            match (plain, l.splitn(4, '\t').nth(3)) {
                (false, _) => println!("{}", l),
                (true, Some(words)) => println!("{}", words),
                (true, None) => {}
            }
        }
    }
    bad
}

pub fn speed() {
    // (`PDF_LOOP=<file>`: only that, opened and read over and over by the new reader, for a
    // profiler.)
    if let Some(b) = std::env::var_os("PDF_LOOP").and_then(|p| std::fs::read(p).ok()) {
        let things = std::env::var("PDF_THINGS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
        let t = std::time::Instant::now();
        let (mut n, mut opening) = (0, 0.0);
        while t.elapsed().as_secs() < 5 {
            let data = b.clone();
            let t = std::time::Instant::now();
            let f = new::PdfFile::open(data);
            opening += t.elapsed().as_secs_f64() * 1000.0;
            if let Ok(f) = f {
                (0..things).for_each(|n| drop(std::hint::black_box(f.get(n))));
            }
            n += 1;
        }
        println!("      {} times, {:.1} ms each, {:.1} of them opening it", n, t.elapsed().as_secs_f64() * 1000.0 / n as f64, opening / n as f64);
        return;
    }
    let mut rows: Vec<(String, Vec<u8>)> = Vec::new();
    for p in ["/usr/share/userguide/The_Official_Raspberry_Pi_Beginners_Guide_6th_Edition.pdf", "/usr/share/doc/shared-mime-info/shared-mime-info-spec.pdf", "/usr/share/cups/data/form_english.pdf"] {
        if let Ok(b) = std::fs::read(p) {
            rows.push((p.rsplit('/').next().unwrap_or("").into(), b));
        }
    }
    for (name, b) in rows {
        let (mut was, mut now, mut all_was, mut all_now) = (f64::MAX, f64::MAX, f64::MAX, f64::MAX);
        let mut pages = 0;
        for _ in 0..3 {
            let data = b.clone();
            let t = std::time::Instant::now();
            let f = old::PdfFile::open(data);
            was = was.min(t.elapsed().as_secs_f64() * 1000.0);
            let t = std::time::Instant::now();
            if let Ok(f) = &f {
                pages = f.pages.len();
                (0..3000).for_each(|n| drop(std::hint::black_box(f.get(n))));
            }
            all_was = all_was.min(t.elapsed().as_secs_f64() * 1000.0);
            let data = b.clone();
            let t = std::time::Instant::now();
            let f = new::PdfFile::open(data);
            now = now.min(t.elapsed().as_secs_f64() * 1000.0);
            let t = std::time::Instant::now();
            if let Ok(f) = &f {
                (0..3000).for_each(|n| drop(std::hint::black_box(f.get(n))));
            }
            all_now = all_now.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("      {} ({} pages, {} KB): opened in {:.1} ms by the Rust, {:.1} with Bravo; its first 3,000 things {:.1} and {:.1}", name, pages, b.len() / 1024, was, now, all_was, all_now);
    }
}

// ---- colour functions --------------------------------------------------------------------------

/// Two functions' answers: the same bits, or both not a number.
fn same_numbers(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()))
}

/// A number as a PDF writes one: small whole numbers and numbers with a few decimals mostly,
/// now and then nought, one, or something large.
fn number_text(d: &mut Dice) -> String {
    match d.below(12) {
        0 => String::from("0"),
        1 => String::from("1"),
        2 => format!("{}", d.below(2000) as i64 - 1000),
        3 => format!("{}.{:04}", d.below(5), d.below(10000)),
        4 => format!("-{}.{:03}", d.below(3), d.below(1000)),
        5 => format!("{}", d.below(40) as i64 - 8),
        _ => format!("0.{:03}", d.below(1000)),
    }
}

fn numbers_text(d: &mut Dice, many: usize) -> String {
    (0..many).map(|_| number_text(d)).collect::<Vec<_>>().join(" ")
}

/// The words of a calculated function made up: numbers, every word there is, braces with
/// `if` and `ifelse` after them, and now and then something that isn't a word at all.
fn calc_text(d: &mut Dice, deep: u32) -> String {
    const WORDS: [&str; 40] = [
        "abs", "add", "atan", "ceiling", "cos", "cvi", "cvr", "div", "exp", "floor", "idiv", "ln", "log", "mod", "mul", "neg", "round", "sin", "sqrt", "sub", "truncate", "and", "bitshift", "eq", "false", "ge", "gt",
        "le", "lt", "ne", "not", "or", "true", "xor", "copy", "dup", "exch", "index", "pop", "roll",
    ];
    let mut out = Vec::new();
    for _ in 0..1 + d.below(14) {
        match d.below(20) {
            0..=6 => out.push(number_text(d)),
            7 if deep < 3 => out.push(format!("{{ {} }} if", calc_text(d, deep + 1))),
            8 if deep < 3 => out.push(format!("{{ {} }} {{ {} }} ifelse", calc_text(d, deep + 1), calc_text(d, deep + 1))),
            9 => out.push(String::from(*d.pick(&["if", "ifelse", "nonsense", "/Name", "(words)", "[", "]", "null", "% a note\n", "2 copy", "3 1 roll", "1 index"]))),
            _ => out.push(String::from(*d.pick(&WORDS))),
        }
    }
    out.join(" ")
}

/// A function made up, written into `things` (with the functions inside it): which thing it
/// is, counted from 1, and whether its samples are of a size the Rust never read rightly
/// (12, 24 or 32 bits) or of one there's no such thing as.
fn made_function(d: &mut Dice, deep: u32, things: &mut Vec<String>) -> (usize, u32) {
    let domain = match d.below(8) {
        0 => String::new(),
        1 => String::from("/Domain [1 0]"),
        2 => format!("/Domain [{}]", numbers_text(d, 2)),
        3 => String::from("/Domain [0 1 0 1 0 1]"),
        _ => String::from("/Domain [0 1]"),
    };
    let outs = 1 + d.below(3) as usize;
    let range = match d.below(6) {
        0 => String::new(),
        1 => format!("/Range [{}]", numbers_text(d, 2 * outs)),
        _ => format!("/Range [{}]", vec!["0 1"; outs].join(" ")),
    };
    let mut odd = 0;
    let made = match d.below(if deep < 2 { 9 } else { 7 }) {
        0 | 1 => {
            let n = *d.pick(&["1", "2", "0.5", "2.2", "3", "0", "-1", "1.5", "1.0", "(no)"]);
            let c = |d: &mut Dice, key: &str| if d.below(5) == 0 { String::new() } else { format!("/{} [{}]", key, numbers_text(d, outs)) };
            format!("<< /FunctionType 2 {} {} {} /N {} >>", domain, c(d, "C0"), c(d, "C1"), n)
        }
        2 | 3 => {
            let sizes: Vec<u64> = (0..1 + d.below(2)).map(|_| 1 + d.below(5)).collect();
            let bits = match d.below(16) {
                0 => {
                    odd = 1;
                    *d.pick(&[12u64, 24, 32])
                }
                1 => {
                    odd = 2;
                    *d.pick(&[0u64, 3, 7, 64, 100])
                }
                _ => *d.pick(&[1u64, 2, 4, 8, 8, 16]),
            };
            let all = sizes.iter().product::<u64>() * outs as u64 * bits;
            let bytes = (all.div_ceil(8) as usize + if d.below(6) == 0 { 0 } else { 2 }).saturating_sub(if d.below(8) == 0 { 2 } else { 0 });
            let hex: String = (0..bytes).map(|_| format!("{:02X}", d.below(256))).collect();
            let more = match d.below(4) {
                0 => format!("/Encode [{}]", numbers_text(d, 2 * sizes.len())),
                1 => format!("/Decode [{}]", numbers_text(d, 2 * outs)),
                _ => String::new(),
            };
            let size: Vec<String> = sizes.iter().map(|s| s.to_string()).collect();
            made_stream(&format!("/FunctionType 0 {} {} /Size [{}] /BitsPerSample {} {} /Filter /ASCIIHexDecode", domain, range, size.join(" "), bits, more), &format!("{}>", hex))
        }
        4 | 5 | 6 => made_stream(&format!("/FunctionType 4 {} {}", domain, range), &format!("{{ {} }}", calc_text(d, 0))),
        7 => {
            let many = 1 + d.below(3) as usize;
            let inside: Vec<String> = (0..many)
                .map(|_| {
                    let (number, inner) = made_function(d, deep + 1, things);
                    // (One inside that the Rust never read rightly makes this one so too.)
                    odd = odd.max(inner.min(1));
                    format!("{} 0 R", number)
                })
                .collect();
            let mut bounds: Vec<u64> = (0..many - 1).map(|_| d.below(1000)).collect();
            if d.below(4) > 0 {
                bounds.sort();
            }
            let bounds: Vec<String> = bounds.iter().map(|b| format!("0.{:03}", b)).collect();
            let encode = if d.below(5) == 0 { String::new() } else { format!("/Encode [{}]", numbers_text(d, 2 * many)) };
            format!("<< /FunctionType 3 {} /Functions [{}] /Bounds [{}] {} >>", domain, inside.join(" "), bounds.join(" "), encode)
        }
        _ => {
            let inside: Vec<String> = (0..1 + d.below(3))
                .map(|_| {
                    let (number, inner) = made_function(d, deep + 1, things);
                    odd = odd.max(inner.min(1));
                    format!("{} 0 R", number)
                })
                .collect();
            format!("[{}]", inside.join(" "))
        }
    };
    things.push(made);
    (things.len(), odd)
}

/// The things of a file with one empty page, for others to be put after.
fn empty_file() -> Vec<String> {
    vec![
        String::from("<< /Type /Catalog /Pages 2 0 R >>"),
        String::from("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        String::from("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>"),
        made_stream("", "q Q"),
    ]
}

/// One function both ways, on the same numbers: how many answers were compared, whether the
/// Rust stopped, and what differs, if anything does.
fn function_both(old_file: &old::PdfFile, new_file: &new::PdfFile, number: u32, given: &[Vec<f32>], odd: u32) -> (usize, bool, Option<String>) {
    use crate::pdf_new::func::Func as NewFunc;
    use crate::reference::pdf::func::Func as OldFunc;
    let was = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| OldFunc::load(old_file, &old_obj::Obj::Ref(number, 0)).map(|f| given.iter().map(|g| f.eval(g)).collect::<Vec<_>>())));
    crate::host_parts::stops_taken();
    let now = NewFunc::load(new_file, &new_obj::Obj::Ref(number, 0)).map(|f| given.iter().map(|g| f.eval(g)).collect::<Vec<_>>());
    if let Some(stop) = crate::host_parts::stops_taken().first() {
        return (0, was.is_err(), Some(format!("the program in Bravo stopped: {}", stop)));
    }
    let Ok(was) = was else { return (0, true, None) };
    match (was, now) {
        // (Samples of 12, 24 or 32 bits were read as 8 by the Rust: not to be held to that.
        // Of a size there's no such thing as, there's no function now.)
        _ if odd == 1 => (0, false, None),
        (_, now) if odd == 2 => (1, false, now.is_some().then(|| String::from("samples of a size there's no such thing as made a function"))),
        (None, None) => (1, false, None),
        (Some(was), Some(now)) => match was.iter().zip(&now).position(|(a, b)| !same_numbers(a, b)) {
            Some(k) => (given.len(), false, Some(format!("given {:?} it gives {:?} where the Rust gave {:?}", given[k], now[k], was[k]))),
            None => (given.len(), false, None),
        },
        (was, now) => (1, false, Some(format!("it is {} where the Rust had {}", if now.is_some() { "a function" } else { "none" }, if was.is_some() { "a function" } else { "none" }))),
    }
}

/// What's handed to a function made up: one to three numbers, mostly between nought and one.
fn given_numbers(d: &mut Dice, many: usize) -> Vec<Vec<f32>> {
    (0..many).map(|_| (0..1 + d.below(3)).map(|_| if d.below(6) == 0 { d.below(4000) as f32 / 100.0 - 20.0 } else { d.below(1001) as f32 / 1000.0 }).collect()).collect()
}

/// Colour functions (`func.bravo`): made-up ones of every kind, and every one in the PDFs
/// here, each asked for its value on many numbers both ways; and samples of 12, 24 and 32
/// bits, which the Rust misread, held to what they should give. How many functions, how
/// many answers, and how often the Rust stopped where the program in Bravo carried on.
fn functions(rounds: usize, files: &[(String, u32, Vec<u8>)]) -> Result<(usize, usize, usize, usize), String> {
    let mut d = Dice(0xc0105 + rounds as u64);
    let (mut made, mut answers, mut stopped, mut real) = (0, 0, 0, 0);
    for round in 0..rounds {
        let mut things = empty_file();
        let mut which = Vec::new();
        for _ in 0..8 {
            which.push(made_function(&mut d, 0, &mut things));
        }
        let data = made_pdf(&things);
        let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.clone()), new::PdfFile::open(data.clone())) else { return Err(format!("round {}: a made-up file couldn't be opened", round)) };
        for (number, odd) in which {
            let given = given_numbers(&mut d, 12);
            let (compared, stop, wrong) = function_both(&old_file, &new_file, number as u32, &given, odd);
            if let Some(why) = wrong {
                // (The function and the ones before it, which it may hold.)
                let near: Vec<String> = (number.saturating_sub(4)..number).map(|k| format!("{}: {}", k + 1, short(things[k].clone()))).collect();
                return Err(format!("round {}, function {}: {}\n{}", round, number, why, near.join("\n")));
            }
            made += 1;
            answers += compared;
            stopped += stop as usize;
        }
    }
    // Calculated functions written to go at each word's edges, on numbers that fill all of
    // 32 bits (where a sum not rounded at once shows).
    const EDGES: [&str; 40] = [
        "mul add", "sub mul", "div add", "dup mul exch dup mul add sqrt", "atan", "exp", "exch pop ln", "pop log", "pop pop 360 mul sin", "pop pop 360 mul cos", "31 bitshift", "pop 1 exch 40 mul cvi bitshift",
        "pop -31 bitshift", "pop 2147483647 exch 40 mul cvi neg bitshift", "1000 mul cvi exch 1000 mul cvi exch idiv", "1000 mul cvi exch 1000 mul cvi exch mod", "3 1 roll", "3 -1 roll", "3 2 roll add",
        "2 copy add", "2 index", "1 2 3 4 5 5 copy 10 copy 20 copy 40 copy 80 copy 7 160 copy add", "1000 mul cvi exch 1000 mul cvi and", "1000 mul cvi exch 1000 mul cvi or",
        "1000 mul cvi exch 1000 mul cvi xor", "1000 mul cvi not", "0.5 gt { 2 mul } { 3 div } ifelse", "0.5 lt { neg } if", "ceiling exch floor add exch round add", "100 mul truncate", "abs neg", "eq",
        "ne exch pop", "ge", "le", "true false and", "2147483647 add cvi 1 add", "-2147483648 -1 idiv", "-2147483648 -1 mod", "sub dup mul 1 exch sub sqrt mul",
    ];
    let mut things = empty_file();
    for words in EDGES {
        things.push(made_stream("/FunctionType 4 /Domain [-10 10 -10 10 -10 10] /Range [-1000000 1000000 -1000000 1000000 -1000000 1000000]", &format!("{{ {} }}", words)));
    }
    let data = made_pdf(&things);
    let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.clone()), new::PdfFile::open(data)) else { return Err(String::from("the file of words at their edges couldn't be opened")) };
    for (k, words) in EDGES.iter().enumerate() {
        let given: Vec<Vec<f32>> = (0..60).map(|n| (0..3).map(|_| (d.below(1 << 24) as f32 / (1 << 24) as f32) * if n % 4 == 3 { -3.0 } else { 1.0 }).collect()).collect();
        let (compared, stop, wrong) = function_both(&old_file, &new_file, 5 + k as u32, &given, 0);
        if let Some(why) = wrong {
            return Err(format!("the words \"{}\": {}", words, why));
        }
        made += 1;
        answers += compared;
        stopped += stop as usize;
    }
    // Samples of 12, 24 and 32 bits: nought and the most there is, read between.
    for (bits, hex) in [(12, "000FFF"), (24, "000000FFFFFF"), (32, "00000000FFFFFFFF"), (12, "FFF000")] {
        let mut things = empty_file();
        things.push(made_stream(&format!("/FunctionType 0 /Domain [0 1] /Range [0 1] /Size [2] /BitsPerSample {} /Filter /ASCIIHexDecode", bits), &format!("{}>", hex)));
        let file = new::PdfFile::open(made_pdf(&things)).map_err(|e| format!("samples of {} bits: {}", bits, e))?;
        let f = crate::pdf_new::func::Func::load(&file, &new_obj::Obj::Ref(things.len() as u32, 0)).ok_or(format!("samples of {} bits made no function", bits))?;
        let rising = hex.starts_with('0');
        for (x, want) in [(0.0f32, 0.0f32), (1.0, 1.0), (0.5, 0.5), (0.25, 0.25)] {
            let want = if rising { want } else { 1.0 - want };
            let got = f.eval(&[x]);
            if got != [want] {
                return Err(format!("samples of {} bits ({}): given {} they give {:?} where {} was wanted", bits, hex, x, got, want));
            }
            answers += 1;
        }
        made += 1;
    }
    // Every function in the files here.
    for (name, most, data) in files {
        let was = std::panic::catch_unwind(|| old::PdfFile::open(data.clone()));
        let (Ok(Ok(old_file)), Ok(new_file)) = (was, new::PdfFile::open(data.clone())) else { continue };
        for number in 1..(*most).min(20000) {
            let o = old_file.get(number);
            if o.as_dict().is_none_or(|about| about.get("FunctionType").is_none()) {
                continue;
            }
            let mut given: Vec<Vec<f32>> = (0..=16).map(|k| vec![k as f32 / 16.0]).collect();
            given.extend((0..=8).map(|k| vec![k as f32 / 8.0, 1.0 - k as f32 / 8.0, k as f32 / 16.0, 0.3]));
            given.extend(given_numbers(&mut d, 8));
            let (compared, stop, wrong) = function_both(&old_file, &new_file, number, &given, 0);
            if let Some(why) = wrong {
                return Err(format!("{}, thing {}: {}", name, number, why));
            }
            real += 1;
            answers += compared;
            stopped += stop as usize;
        }
    }
    Ok((made, real, answers, stopped))
}

/// `bravotest pdf functions speed`: how long a function's value takes each way: an
/// exponential one (what most gradients are), a table of samples, and a calculated one.
pub fn functions_speed() {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    let mut things = empty_file();
    things.push(String::from("<< /FunctionType 2 /Domain [0 1] /C0 [0.1 0.2 0.3] /C1 [0.9 0.5 0.1] /N 2.2 >>"));
    things.push(made_stream("/FunctionType 0 /Domain [0 1] /Range [0 1 0 1 0 1] /Size [4] /BitsPerSample 8 /Filter /ASCIIHexDecode", "00102030405060708090A0B0>"));
    things.push(made_stream("/FunctionType 4 /Domain [0 1] /Range [0 1 0 1 0 1]", "{ dup 360 mul sin 2 div 0.5 add exch dup dup mul exch 0.5 gt { 1 exch sub } if }"));
    let data = made_pdf(&things);
    let (Ok(old_file), Ok(new_file)) = (old::PdfFile::open(data.clone()), new::PdfFile::open(data)) else { return };
    for (number, what) in [(5u32, "an exponential function"), (6, "a table of samples"), (7, "a calculated function")] {
        let (Some(was), Some(now)) = (crate::reference::pdf::func::Func::load(&old_file, &old_obj::Obj::Ref(number, 0)), crate::pdf_new::func::Func::load(&new_file, &new_obj::Obj::Ref(number, 0))) else { continue };
        // (`SPEED_ONLY=5`, `6` or `7`: only that kind of function, for a profiler.)
        if std::env::var("SPEED_ONLY").is_ok_and(|only| only.parse::<u32>().is_ok_and(|n| n != number)) {
            continue;
        }
        let times = 100_000;
        let t = std::time::Instant::now();
        let mut sum = 0.0f32;
        for k in 0..times {
            sum += was.eval(&[k as f32 / times as f32])[0];
        }
        let old_ns = t.elapsed().as_nanos() as f64 / times as f64;
        let t = std::time::Instant::now();
        let mut sum2 = 0.0f32;
        for k in 0..times {
            sum2 += now.eval(&[k as f32 / times as f32])[0];
        }
        let new_ns = t.elapsed().as_nanos() as f64 / times as f64;
        // (And how many times a value takes memory, each way.)
        let took_old = crate::taken(|| was.eval(&[0.7])[0]).1;
        let took_new = crate::taken(|| now.eval(&[0.7])[0]).1;
        println!("{}: {:.0} ns a value in Rust, {:.0} ns in Bravo ({:.1} times); the sums of all {} values {} and {}; memory taken {} times a value in Rust, {} in Bravo", what, old_ns, new_ns, new_ns / old_ns, times, sum, sum2, took_old, took_new);
    }
}

/// `bravotest pdf functions [ROUNDS]`: only the colour functions.
pub fn functions_only(score: &mut Score, rounds: usize) {
    crate::host_parts::with_machine_code(|code| {
        bravotest::bravo::native::make(code, &mut |b| crate::runnable(b));
    });
    crate::six::part(score, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf"), "func");
    functions_checked(score, rounds, &own_files());
}

/// The PDFs this computer has to try things on: each with its name, how many things it says
/// it has, and its bytes.
pub(crate) fn own_files() -> Vec<(String, u32, Vec<u8>)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut files = Vec::new();
    if std::env::var("PDF_OWN").is_ok_and(|v| v == "0") {
        return files;
    }
    for folder in [String::from("/usr/share/cups/data"), String::from("/usr/share/doc/shared-mime-info"), format!("{home}/.cache/theos-fonts-test"), format!("{home}/.cache/theos-test/pdfs"), format!("{home}/.cache/theos-test/recipes/real")] {
        let mut here: Vec<_> = std::fs::read_dir(&folder).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect()).unwrap_or_default();
        here.sort();
        for p in here {
            if let Ok(b) = std::fs::read(&p) {
                if b.len() < 40 << 20 {
                    let most = old::PdfFile::open(b.clone()).ok().and_then(|f| f.trailer.get("Size").and_then(|s| s.as_i64())).unwrap_or(0).clamp(0, 200000) as u32;
                    files.push((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), most, b));
                }
            }
        }
    }
    files
}

fn functions_checked(score: &mut Score, rounds: usize, files: &[(String, u32, Vec<u8>)]) {
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| functions(rounds, files))).unwrap_or_else(|_| Err(String::from("something stopped the program")));
    std::panic::set_hook(quiet);
    let (made, real, answers, stopped) = done.clone().unwrap_or((0, 0, 0, 0));
    score.check(&format!("pdf: colour functions give the bits the Rust gave ({} made up and {} from the files here, {} answers; the Rust stopped on {} of them, the program in Bravo on none)", made, real, answers, stopped), done.is_ok(), || done.clone().err().unwrap_or_default());
}
