//! Bravo's reader, first half: a program's text cut into words, numbers, texts and signs.
//!
//! A line is a statement, so the ends of lines are kept (`Newline`), except inside brackets
//! and after something that can't end a statement (a sign such as `+` or a comma, or `and`,
//! `or`, `not`, `is`, `div`, `mod`), where the statement runs on. Comments (`--` to the end
//! of the line) are kept too: the formatter puts them back.

use alloc::string::String;
use alloc::vec::Vec;

use super::Problem;

/// The words that are part of the language and can't be names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kw {
    And,
    Change,
    Choice,
    Div,
    Each,
    Else,
    End,
    Fail,
    False,
    For,
    Function,
    Have,
    If,
    In,
    Is,
    Leave,
    Let,
    Maybe,
    Mod,
    Not,
    Nothing,
    Of,
    Or,
    Record,
    Repeat,
    Return,
    Returns,
    Show,
    Skip,
    Then,
    True,
    Try,
    Use,
    Var,
    When,
    While,
}

const WORDS: [(&str, Kw); 36] = [
    ("and", Kw::And),
    ("change", Kw::Change),
    ("choice", Kw::Choice),
    ("div", Kw::Div),
    ("each", Kw::Each),
    ("else", Kw::Else),
    ("end", Kw::End),
    ("fail", Kw::Fail),
    ("false", Kw::False),
    ("for", Kw::For),
    ("function", Kw::Function),
    ("have", Kw::Have),
    ("if", Kw::If),
    ("in", Kw::In),
    ("is", Kw::Is),
    ("leave", Kw::Leave),
    ("let", Kw::Let),
    ("maybe", Kw::Maybe),
    ("mod", Kw::Mod),
    ("not", Kw::Not),
    ("nothing", Kw::Nothing),
    ("of", Kw::Of),
    ("or", Kw::Or),
    ("record", Kw::Record),
    ("repeat", Kw::Repeat),
    ("return", Kw::Return),
    ("returns", Kw::Returns),
    ("show", Kw::Show),
    ("skip", Kw::Skip),
    ("then", Kw::Then),
    ("true", Kw::True),
    ("try", Kw::Try),
    ("use", Kw::Use),
    ("var", Kw::Var),
    ("when", Kw::When),
    ("while", Kw::While),
];

impl Kw {
    pub fn word(self) -> &'static str {
        WORDS.iter().find(|w| w.1 == self).map_or("", |w| w.0)
    }
    fn of(word: &str) -> Option<Kw> {
        WORDS.iter().find(|w| w.0 == word).map(|w| w.1)
    }
}

/// Is this word one of the language's own?
pub fn is_keyword(word: &str) -> bool {
    Kw::of(word).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sym {
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Dot,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Amp,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Sym {
    pub fn text(self) -> &'static str {
        match self {
            Sym::LParen => "(",
            Sym::RParen => ")",
            Sym::LBracket => "[",
            Sym::RBracket => "]",
            Sym::Comma => ",",
            Sym::Colon => ":",
            Sym::Dot => ".",
            Sym::Assign => "=",
            Sym::Plus => "+",
            Sym::Minus => "-",
            Sym::Star => "*",
            Sym::Slash => "/",
            Sym::Amp => "&",
            Sym::Lt => "<",
            Sym::Le => "<=",
            Sym::Gt => ">",
            Sym::Ge => ">=",
        }
    }
}

/// A piece of a text in quotes: letters as they are, or `{...}`, something to work out and
/// put there (its own text, and where it starts).
#[derive(Clone, PartialEq, Debug)]
pub enum TextPart {
    Lit(String),
    Code(String, u32, u32),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Tok {
    /// A name starting with a small letter (or `_`).
    Name(String),
    /// A name starting with a capital: a record's or a choice's.
    TypeName(String),
    /// A whole number, and how it was written.
    Whole(i64, String),
    Number(f64, String),
    Text(Vec<TextPart>),
    Key(Kw),
    Sym(Sym),
    Newline,
    Comment(String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
    pub col: u32,
}

/// After this, a statement can't be over: the next line carries on.
fn carries_on(t: &Tok) -> bool {
    match t {
        Tok::Sym(s) => !matches!(s, Sym::RParen | Sym::RBracket),
        Tok::Key(k) => matches!(k, Kw::And | Kw::Or | Kw::Not | Kw::Is | Kw::Div | Kw::Mod),
        _ => false,
    }
}

/// `src` as tokens; `line` and `col` are where it starts (1, 1 for a file; a `{...}` in a
/// text is read from where it stands).
pub fn lex(src: &str, line: u32, col: u32) -> Result<Vec<Token>, Problem> {
    let chars: Vec<char> = src.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let (mut i, mut line, mut col) = (0usize, line, col);
    // How many brackets are open: inside them a line's end doesn't end the statement.
    let mut open = 0u32;
    while i < chars.len() {
        let c = chars[i];
        let (at_line, at_col) = (line, col);
        let push = |out: &mut Vec<Token>, tok: Tok| out.push(Token { tok, line: at_line, col: at_col });
        match c {
            ' ' | '\t' | '\r' => {
                i += 1;
                col += 1;
            }
            '\n' => {
                let last = out.iter().rev().map(|t| &t.tok).find(|t| !matches!(t, Tok::Comment(_)));
                if open == 0 && !last.is_some_and(carries_on) {
                    push(&mut out, Tok::Newline);
                }
                i += 1;
                line += 1;
                col = 1;
            }
            '-' if chars.get(i + 1) == Some(&'-') => {
                let start = i + 2;
                let mut j = start;
                while j < chars.len() && chars[j] != '\n' {
                    j += 1;
                }
                let text: String = chars[start..j].iter().collect();
                // (As written, but for the first space and whatever trails.)
                let text = text.trim_end();
                push(&mut out, Tok::Comment(String::from(text.strip_prefix(' ').unwrap_or(text))));
                col += (j - i) as u32;
                i = j;
            }
            '"' => {
                let (parts, len) = text(&chars[i..], line, col)?;
                push(&mut out, Tok::Text(parts));
                i += len;
                col += len as u32;
            }
            c if c.is_ascii_digit() => {
                let (tok, len) = number(&chars[i..], line, col)?;
                push(&mut out, tok);
                i += len;
                col += len as u32;
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut j = i;
                while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                let word: String = chars[i..j].iter().collect();
                let tok = match Kw::of(&word) {
                    Some(k) => Tok::Key(k),
                    None if c.is_uppercase() => Tok::TypeName(word),
                    None => Tok::Name(word),
                };
                push(&mut out, tok);
                col += (j - i) as u32;
                i = j;
            }
            _ => {
                let two = chars.get(i + 1).copied();
                let (sym, len) = match (c, two) {
                    ('<', Some('=')) => (Sym::Le, 2),
                    ('>', Some('=')) => (Sym::Ge, 2),
                    ('=', Some('=')) => return Err(Problem::new(line, col, "to compare two things write `is`, not `==`")),
                    ('!', Some('=')) => return Err(Problem::new(line, col, "to say two things differ write `is not`, not `!=`")),
                    ('(', _) => (Sym::LParen, 1),
                    (')', _) => (Sym::RParen, 1),
                    ('[', _) => (Sym::LBracket, 1),
                    (']', _) => (Sym::RBracket, 1),
                    (',', _) => (Sym::Comma, 1),
                    (':', _) => (Sym::Colon, 1),
                    ('.', _) => (Sym::Dot, 1),
                    ('=', _) => (Sym::Assign, 1),
                    ('+', _) => (Sym::Plus, 1),
                    ('-', _) => (Sym::Minus, 1),
                    ('*', _) => (Sym::Star, 1),
                    ('/', _) => (Sym::Slash, 1),
                    ('&', _) => (Sym::Amp, 1),
                    ('<', _) => (Sym::Lt, 1),
                    ('>', _) => (Sym::Gt, 1),
                    _ => return Err(Problem::new(line, col, alloc::format!("`{}` isn't something Bravo uses here", c))),
                };
                match sym {
                    Sym::LParen | Sym::LBracket => open += 1,
                    Sym::RParen | Sym::RBracket => open = open.saturating_sub(1),
                    _ => {}
                }
                push(&mut out, Tok::Sym(sym));
                i += len;
                col += len as u32;
            }
        }
    }
    out.push(Token { tok: Tok::Eof, line, col });
    Ok(out)
}

/// A number starting at `c[0]`: the token, and how many characters it took.
fn number(c: &[char], line: u32, col: u32) -> Result<(Tok, usize), Problem> {
    let too_big = || Problem::new(line, col, "this whole number is too big (the most is 9,223,372,036,854,775,807)");
    if c[0] == '0' && matches!(c.get(1), Some('x') | Some('X')) {
        let mut j = 2;
        while j < c.len() && (c[j].is_ascii_hexdigit() || c[j] == '_') {
            j += 1;
        }
        let digits: String = c[2..j].iter().filter(|d| **d != '_').collect();
        if digits.is_empty() {
            return Err(Problem::new(line, col, "`0x` needs digits after it"));
        }
        let v = i64::from_str_radix(&digits, 16).map_err(|_| too_big())?;
        return Ok((Tok::Whole(v, c[..j].iter().collect()), j));
    }
    let mut j = 0;
    let digits = |j: &mut usize| {
        while *j < c.len() && (c[*j].is_ascii_digit() || c[*j] == '_') {
            *j += 1;
        }
    };
    digits(&mut j);
    let mut real = false;
    if c.get(j) == Some(&'.') && c.get(j + 1).is_some_and(|d| d.is_ascii_digit()) {
        real = true;
        j += 1;
        digits(&mut j);
    }
    if c.get(j) == Some(&'.') && !c.get(j + 1).is_some_and(|d| d.is_alphabetic() || *d == '_') {
        return Err(Problem::new(line, col + j as u32, "a number needs digits after its point (`1.5`, `1.0`)"));
    }
    if matches!(c.get(j), Some('e') | Some('E')) {
        let mut k = j + 1;
        if matches!(c.get(k), Some('+') | Some('-')) {
            k += 1;
        }
        if c.get(k).is_some_and(|d| d.is_ascii_digit()) {
            real = true;
            j = k;
            digits(&mut j);
        }
    }
    if c.get(j).is_some_and(|d| d.is_alphabetic()) {
        return Err(Problem::new(line, col + j as u32, "a name can't start with a number"));
    }
    let raw: String = c[..j].iter().collect();
    let plain: String = raw.chars().filter(|d| *d != '_').collect();
    if real {
        let v: f64 = plain.parse().map_err(|_| Problem::new(line, col, "this number isn't written right"))?;
        Ok((Tok::Number(v, raw), j))
    } else {
        let v: i64 = plain.parse().map_err(|_| too_big())?;
        Ok((Tok::Whole(v, raw), j))
    }
}

/// A text in quotes starting at `c[0]`: its parts, and how many characters it took.
fn text(c: &[char], line: u32, col: u32) -> Result<(Vec<TextPart>, usize), Problem> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut j = 1;
    loop {
        let Some(&ch) = c.get(j) else { return Err(Problem::new(line, col, "this text has no closing `\"`")) };
        match ch {
            '\n' => return Err(Problem::new(line, col, "this text has no closing `\"` on its line")),
            '"' => {
                j += 1;
                break;
            }
            '\\' => {
                let e = c.get(j + 1).copied();
                lit.push(match e {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    Some('{') => '{',
                    Some('}') => '}',
                    _ => return Err(Problem::new(line, col + j as u32, "after `\\` in a text comes one of: n, t, r, \", \\, {, }")),
                });
                j += 2;
            }
            '{' => {
                // Up to the `}` that closes it (texts and braces inside it skipped over).
                let start = j + 1;
                let (mut k, mut depth, mut quoted) = (start, 1u32, false);
                loop {
                    let Some(&d) = c.get(k) else { return Err(Problem::new(line, col + j as u32, "this `{` in a text has no closing `}`")) };
                    match d {
                        '\n' => return Err(Problem::new(line, col + j as u32, "this `{` in a text has no closing `}`")),
                        '\\' if quoted => k += 1,
                        '"' => quoted = !quoted,
                        '{' if !quoted => depth += 1,
                        '}' if !quoted => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                if !lit.is_empty() {
                    parts.push(TextPart::Lit(core::mem::take(&mut lit)));
                }
                parts.push(TextPart::Code(c[start..k].iter().collect(), line, col + start as u32));
                j = k + 1;
            }
            _ => {
                lit.push(ch);
                j += 1;
            }
        }
    }
    if !lit.is_empty() || parts.is_empty() {
        parts.push(TextPart::Lit(lit));
    }
    Ok((parts, j))
}

/// A text's letters as they're written between quotes.
pub(crate) fn quoted(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            _ => out.push(c),
        }
    }
}
