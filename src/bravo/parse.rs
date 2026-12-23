//! Bravo's reader, second half: tokens into the tree (`ast`).
//!
//! One statement a line; a block opens with a word and closes with `end`. The first thing
//! that isn't written right stops the reading, with a message that says what was expected.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::ast::*;
use super::lex::{self, Kw, Sym, TextPart, Tok, Token};
use super::Problem;

/// How deep expressions and blocks may nest (so a silly program can't use up the stack).
const DEEPEST: u32 = 120;

struct Parser {
    toks: Vec<Token>,
    at: usize,
    depth: u32,
    /// Inside a text's `{...}`, where there's no room for comments.
    in_text: bool,
    /// How far in each of the comments last gathered by `leads` stood (0 for a blank line).
    cols: Vec<u32>,
    /// Comments that stood just before an `is` or `else`, no further in than it: they're
    /// about what follows, and wait here for it.
    spare: Vec<Lead>,
    /// Inside a window's description, where `column`, `row`, `label`, `button`, `field`,
    /// `tick` and `space` are the things on the screen (and not inside a button's `does`,
    /// which is ordinary code).
    in_window: bool,
    /// Inside a canvas's drawing (how many deep), where `pressed x, y does` ends it.
    in_canvas: u32,
}

/// The words that are things on the screen, in a window's description.
const WIDGETS: [&str; 17] = ["column", "row", "label", "button", "field", "tick", "space", "every", "pick", "canvas", "dialog", "menu", "item", "slider", "typed", "opened", "closing"];
/// What a canvas can be told of the pointer, in the order they're written after what draws
/// it: each a word, two names for where, `does`, and its lines.
const HELD: [&str; 4] = ["pressed", "dragged", "released", "scrolled"];

type Res<T> = Result<T, Problem>;

pub fn program(toks: Vec<Token>) -> Res<Program> {
    let mut p = Parser { toks, at: 0, depth: 0, in_text: false, cols: Vec::new(), spare: Vec::new(), in_window: false, in_canvas: 0 };
    let mut items = Vec::new();
    loop {
        let lead = p.leads()?;
        if p.peek() == &Tok::Eof {
            return Ok(Program { items, tail: lead });
        }
        items.push(p.item(lead)?);
    }
}

/// What's in a text's `{...}`, as an expression.
fn inside_text(code: &str, line: u32, col: u32, depth: u32) -> Res<Expr> {
    let mut p = Parser { toks: lex::lex(code, line, col)?, at: 0, depth, in_text: true, cols: Vec::new(), spare: Vec::new(), in_window: false, in_canvas: 0 };
    if p.peek() == &Tok::Eof {
        return Err(Problem::new(line, col, "there's nothing between `{` and `}` (for a `{` itself write `\\{`)"));
    }
    let e = p.expr()?;
    if p.peek() != &Tok::Eof {
        return Err(p.wanted("`}`"));
    }
    Ok(e)
}

/// Comments from just before an `else` (or the like) and from the end of its line, kept as
/// the first things in the block that follows it.
fn noted(block: &mut Block, before: Vec<Lead>, note: Option<String>) {
    let mut first: Vec<Lead> = before.into_iter().filter(|l| matches!(l, Lead::Comment(_))).collect();
    first.extend(note.map(Lead::Comment));
    if first.is_empty() {
        return;
    }
    match block.stmts.first_mut() {
        Some(s) => {
            first.append(&mut s.lead);
            s.lead = first;
        }
        None => {
            first.append(&mut block.tail);
            block.tail = first;
        }
    }
}

fn said(t: &Tok) -> String {
    match t {
        Tok::Name(n) | Tok::TypeName(n) => format!("`{}`", n),
        Tok::Whole(_, raw) | Tok::Number(_, raw) => format!("`{}`", raw),
        Tok::Text(_) => String::from("a text"),
        Tok::Key(k) => format!("`{}`", k.word()),
        Tok::Sym(s) => format!("`{}`", s.text()),
        Tok::Newline => String::from("the end of the line"),
        Tok::Comment(_) => String::from("a comment (which goes at a line's end, or on a line of its own between statements or between the things in brackets)"),
        Tok::Eof => String::from("the end of the program"),
    }
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.at].tok
    }
    fn peek2(&self) -> &Tok {
        &self.toks[(self.at + 1).min(self.toks.len() - 1)].tok
    }
    fn here(&self) -> (u32, u32) {
        (self.toks[self.at].line, self.toks[self.at].col)
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.at].tok.clone();
        if self.at + 1 < self.toks.len() {
            self.at += 1;
        }
        t
    }
    fn wanted(&self, what: &str) -> Problem {
        let (line, col) = self.here();
        Problem::new(line, col, format!("{} was expected here, not {}", what, said(self.peek())))
    }
    fn is_kw(&self, k: Kw) -> bool {
        self.peek() == &Tok::Key(k)
    }
    fn is_sym(&self, s: Sym) -> bool {
        self.peek() == &Tok::Sym(s)
    }
    fn eat_kw(&mut self, k: Kw) -> bool {
        let yes = self.is_kw(k);
        if yes {
            self.next();
        }
        yes
    }
    fn eat_sym(&mut self, s: Sym) -> bool {
        let yes = self.is_sym(s);
        if yes {
            self.next();
        }
        yes
    }
    fn kw(&mut self, k: Kw) -> Res<()> {
        if self.eat_kw(k) { Ok(()) } else { Err(self.wanted(&format!("`{}`", k.word()))) }
    }
    fn sym(&mut self, s: Sym) -> Res<()> {
        if self.eat_sym(s) { Ok(()) } else { Err(self.wanted(&format!("`{}`", s.text()))) }
    }
    /// A word that only means something in this place (`from`, `step`, `times`, `can`...).
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Name(n) if n == w)
    }
    fn word(&mut self, w: &str) -> Res<()> {
        if self.is_word(w) {
            self.next();
            Ok(())
        } else {
            Err(self.wanted(&format!("`{}`", w)))
        }
    }
    fn name(&mut self, what: &str) -> Res<String> {
        match self.peek().clone() {
            Tok::Name(n) => {
                self.next();
                Ok(n)
            }
            Tok::TypeName(n) => {
                let (line, col) = self.here();
                Err(Problem::new(line, col, format!("{} starts with a small letter (`{}` starts with a capital, as records' and choices' names do)", what, n)))
            }
            Tok::Key(k) => {
                let (line, col) = self.here();
                Err(Problem::new(line, col, format!("`{}` is one of Bravo's own words and can't be {}", k.word(), what)))
            }
            _ => Err(self.wanted(what)),
        }
    }
    fn type_name(&mut self, what: &str) -> Res<String> {
        match self.peek().clone() {
            Tok::TypeName(n) => {
                self.next();
                Ok(n)
            }
            Tok::Name(n) => {
                let (line, col) = self.here();
                Err(Problem::new(line, col, format!("{} starts with a capital letter (`{}` doesn't)", what, n)))
            }
            _ => Err(self.wanted(what)),
        }
    }

    /// The comments and blank lines before something.
    fn leads(&mut self) -> Res<Vec<Lead>> {
        let mut out = Vec::new();
        self.cols.clear();
        loop {
            match self.peek().clone() {
                Tok::Comment(c) => {
                    self.cols.push(self.here().1);
                    self.next();
                    out.push(Lead::Comment(c));
                    if !matches!(self.peek(), Tok::Eof) {
                        self.newline()?;
                    }
                }
                Tok::Newline => {
                    self.cols.push(0);
                    self.next();
                    out.push(Lead::Blank);
                }
                _ => return Ok(out),
            }
        }
    }
    fn newline(&mut self) -> Res<()> {
        match self.peek() {
            Tok::Newline => {
                self.next();
                Ok(())
            }
            Tok::Eof => Ok(()),
            _ => Err(self.wanted("the end of the line")),
        }
    }
    /// The end of a line, with the comment on it if there is one.
    fn line_end(&mut self) -> Res<Option<String>> {
        let trail = match self.peek().clone() {
            Tok::Comment(c) => {
                self.next();
                Some(c)
            }
            _ => None,
        };
        self.newline()?;
        Ok(trail)
    }
    fn deeper(&mut self) -> Res<()> {
        self.depth += 1;
        if self.depth > DEEPEST {
            let (line, col) = self.here();
            return Err(Problem::new(line, col, "this is nested too deeply: break it into smaller parts"));
        }
        Ok(())
    }

    // ---- what a file holds ------------------------------------------------------------------

    fn item(&mut self, lead: Vec<Lead>) -> Res<Item> {
        let (line, _) = self.here();
        match self.peek().clone() {
            Tok::Key(Kw::Record) => {
                self.next();
                let name = self.type_name("a record's name")?;
                let trail = self.line_end()?;
                let mut fields = Vec::new();
                let tail = loop {
                    let lead = self.leads()?;
                    if self.eat_kw(Kw::End) {
                        break lead;
                    }
                    let (line, _) = self.here();
                    let name = self.name("a field's name")?;
                    self.sym(Sym::Colon)?;
                    let ty = self.ty()?;
                    let default = if self.eat_sym(Sym::Assign) { Some(self.expr()?) } else { None };
                    let trail = self.line_end()?;
                    fields.push(FieldDecl { lead, name, ty, default, line, trail, fresh: false });
                };
                self.item_end()?;
                Ok(Item { lead, kind: ItemKind::Record(RecordDecl { name, fields, tail }), line, trail })
            }
            Tok::Key(Kw::Choice) => {
                self.next();
                let name = self.type_name("a choice's name")?;
                let trail = self.line_end()?;
                let mut cases = Vec::new();
                let tail = loop {
                    let lead = self.leads()?;
                    if self.eat_kw(Kw::End) {
                        break lead;
                    }
                    let (line, _) = self.here();
                    let name = self.name("a case's name")?;
                    let mut fields = Vec::new();
                    if self.eat_sym(Sym::LParen) {
                        loop {
                            let f = self.name("a name for what the case holds")?;
                            self.sym(Sym::Colon)?;
                            fields.push((f, self.ty()?));
                            if !self.eat_sym(Sym::Comma) {
                                break;
                            }
                        }
                        self.sym(Sym::RParen)?;
                    }
                    let trail = self.line_end()?;
                    cases.push(CaseDecl { lead, name, fields, line, trail });
                };
                self.item_end()?;
                Ok(Item { lead, kind: ItemKind::Choice(ChoiceDecl { name, cases, tail }), line, trail })
            }
            Tok::Key(Kw::Function) => {
                self.next();
                let name = self.name("a function's name")?;
                self.sym(Sym::LParen)?;
                let mut params = Vec::new();
                if !self.is_sym(Sym::RParen) {
                    loop {
                        let (line, _) = self.here();
                        let change = self.eat_kw(Kw::Change);
                        let pname = self.name("a parameter's name")?;
                        self.sym(Sym::Colon)?;
                        params.push(Param { change, name: pname, ty: self.ty()?, line });
                        if !self.eat_sym(Sym::Comma) {
                            break;
                        }
                    }
                }
                self.sym(Sym::RParen)?;
                let returns = if self.eat_kw(Kw::Returns) { Some(self.ty()?) } else { None };
                let can_fail = if self.is_word("can") {
                    self.next();
                    self.kw(Kw::Fail)?;
                    true
                } else {
                    false
                };
                let trail = self.line_end()?;
                let body = self.block()?;
                self.kw(Kw::End)?;
                self.item_end()?;
                Ok(Item { lead, kind: ItemKind::Function(FunctionDecl { name, params, returns, can_fail, body }), line, trail })
            }
            Tok::Key(Kw::Let) => {
                self.next();
                let name = self.name("a name")?;
                let ty = if self.eat_sym(Sym::Colon) { Some(self.ty()?) } else { None };
                self.sym(Sym::Assign)?;
                let value = self.expr()?;
                let trail = self.line_end()?;
                Ok(Item { lead, kind: ItemKind::Constant { name, ty, value }, line, trail })
            }
            Tok::Key(Kw::Use) if matches!(self.peek2(), Tok::Text(_)) => {
                self.next();
                let name = self.plain_text("a file's name")?;
                let trail = self.line_end()?;
                Ok(Item { lead, kind: ItemKind::UseFile { name }, line, trail })
            }
            Tok::Key(Kw::Use) => {
                self.next();
                let name = self.name("a sub-language's name (`use graphics`, `use data`), or a file's between quotes (`use \"shapes\"`)")?;
                let trail = self.line_end()?;
                Ok(Item { lead, kind: ItemKind::Use { name }, line, trail })
            }
            Tok::Key(Kw::Var) => Err(Problem::new(line, 1, "outside a function only `let` is allowed: something that changes belongs inside one")),
            // An app's three parts (their words mean something only here, at a line's start
            // outside the functions).
            Tok::Name(n) if n == "app" && matches!(self.peek2(), Tok::Text(_)) => {
                self.next();
                let name = self.plain_text("an app's name")?;
                let trail = self.line_end()?;
                Ok(Item { lead, kind: ItemKind::App { name }, line, trail })
            }
            Tok::Name(n) if n == "state" && matches!(self.peek2(), Tok::Newline | Tok::Comment(_)) => {
                self.next();
                let trail = self.line_end()?;
                let mut fields = Vec::new();
                let tail = loop {
                    let lead = self.leads()?;
                    if self.eat_kw(Kw::End) {
                        break lead;
                    }
                    let (line, _) = self.here();
                    // (`fresh` before a name: it means that only here, and only before a
                    // name, so something called `fresh` is still a name.)
                    let fresh = matches!(self.peek(), Tok::Name(n) if n == "fresh") && matches!(self.peek2(), Tok::Name(_));
                    if fresh {
                        self.next();
                    }
                    let name = self.name("a name for something the app remembers")?;
                    self.sym(Sym::Colon)?;
                    let ty = self.ty()?;
                    let default = if self.eat_sym(Sym::Assign) { Some(self.expr()?) } else { None };
                    let trail = self.line_end()?;
                    fields.push(FieldDecl { lead, name, ty, default, line, trail, fresh });
                };
                self.item_end()?;
                Ok(Item { lead, kind: ItemKind::State { fields, tail }, line, trail })
            }
            Tok::Name(n) if n == "window" && matches!(self.peek2(), Tok::Text(_)) => {
                self.next();
                let title = self.primary()?;
                let size = if self.is_word("size") {
                    self.next();
                    let wide = self.whole("how wide the window is, in dots")?;
                    self.word("by")?;
                    Some((wide, self.whole("how tall the window is, in dots")?))
                } else {
                    None
                };
                // (An app's other windows: shown while one of the state's truths is true.)
                let when = if matches!(self.peek(), Tok::Key(Kw::When)) {
                    self.next();
                    Some(self.postfix()?)
                } else {
                    None
                };
                let trail = self.line_end()?;
                self.in_window = true;
                let body = self.block();
                self.in_window = false;
                let body = body?;
                self.kw(Kw::End)?;
                self.item_end()?;
                Ok(Item { lead, kind: ItemKind::Window { title, size, when, body }, line, trail })
            }
            _ => Err(self.wanted("`function`, `record`, `choice`, `let` or `use`")),
        }
    }

    /// A text with nothing worked out inside it: a name between quotes.
    fn plain_text(&mut self, what: &str) -> Res<String> {
        let (line, col) = self.here();
        match self.peek().clone() {
            Tok::Text(parts) => {
                self.next();
                let mut out = String::new();
                for p in parts {
                    match p {
                        TextPart::Lit(s) => out.push_str(&s),
                        TextPart::Code(..) => return Err(Problem::new(line, col, format!("{} is plain words between quotes, with no `{{...}}` in them", what))),
                    }
                }
                Ok(out)
            }
            _ => Err(self.wanted(&format!("{}, between quotes", what))),
        }
    }

    /// A whole number, written out.
    fn whole(&mut self, what: &str) -> Res<(i64, String)> {
        match self.peek().clone() {
            Tok::Whole(v, raw) => {
                self.next();
                Ok((v, raw))
            }
            _ => Err(self.wanted(what)),
        }
    }

    /// `does`, the lines of what's done, and `end` (after an `every` or an `item`). What's
    /// done is ordinary code: nothing in it goes on the screen.
    fn does(&mut self, word: &str, trail: &mut Option<String>) -> Res<Block> {
        if !self.is_word("does") {
            return Err(self.wanted(&format!("`does` (what it does: `{} ... does`, the lines of it, `end`)", word)));
        }
        self.next();
        *trail = self.line_end()?;
        self.in_window = false;
        let does = self.block();
        self.in_window = true;
        let does = does?;
        self.block_end(word)?;
        Ok(does)
    }

    /// One of the things on the screen, in a window's description.
    fn widget(&mut self, word: &str, trail: &mut Option<String>) -> Res<StmtKind> {
        self.next();
        Ok(match word {
            "column" | "row" => {
                *trail = self.line_end()?;
                let body = self.block()?;
                self.block_end(word)?;
                if word == "column" { StmtKind::Column(body) } else { StmtKind::Row(body) }
            }
            "label" => {
                let words = self.expr()?;
                *trail = self.line_end()?;
                StmtKind::Label(words)
            }
            "button" => {
                let label = self.expr()?;
                if !self.is_word("does") {
                    return Err(self.wanted("`does` (a button says what it does: `button \"Add\" does`, the lines of it, `end`)"));
                }
                self.next();
                *trail = self.line_end()?;
                // (What a button does is ordinary code: nothing in it goes on the screen.)
                self.in_window = false;
                let does = self.block();
                self.in_window = true;
                let does = does?;
                self.block_end("button")?;
                StmtKind::Button { label, does }
            }
            "every" => {
                let seconds = self.expr()?;
                if !self.is_word("seconds") {
                    return Err(self.wanted("`seconds` (how often: `every 2 seconds does`, the lines of it, `end`)"));
                }
                self.next();
                let does = self.does(word, trail)?;
                StmtKind::Every { seconds, does }
            }
            "pick" => {
                let items = self.expr()?;
                if !self.is_word("into") {
                    return Err(self.wanted("`into` and the name in the state that says which is picked (`pick names into chosen`)"));
                }
                self.next();
                let into = self.postfix()?;
                *trail = self.line_end()?;
                StmtKind::Pick { items, into }
            }
            "typed" => {
                let key = self.name("a name for the key that was pressed (`typed key does`, the lines of it, `end`)")?;
                let does = self.does(word, trail)?;
                StmtKind::Typed { key, does }
            }
            "closing" => {
                let does = self.does(word, trail)?;
                StmtKind::Closing { does }
            }
            "opened" => {
                let place = self.name("a name for which of its things the app is opened at (`opened place does`, the lines of it, `end`)")?;
                let does = self.does(word, trail)?;
                StmtKind::Opened { place, does }
            }
            "canvas" => {
                // (`canvas fills`: as big as the room there is. Or so many dots by so many.)
                let fills = self.is_word("fills");
                let (wide, tall) = if fills {
                    self.next();
                    ((0, String::new()), (0, String::new()))
                } else {
                    let wide = self.whole("how wide the canvas is, in dots (`canvas 300 by 200`), or `fills` for one as big as the window has room for")?;
                    self.word("by")?;
                    (wide, self.whole("how tall the canvas is, in dots")?)
                };
                *trail = self.line_end()?;
                // (What draws it is ordinary code: nothing in it goes on the screen but
                // by the `graphics` words. After it, what the pointer on it does, each with
                // names for where: a press, the pointer moving on with the button down, the
                // button let go.)
                self.in_window = false;
                self.in_canvas += 1;
                let parsed = (|| {
                    let draws = self.block()?;
                    let mut held: [Option<crate::bravo::ast::Pressed>; 4] = [None, None, None, None];
                    let mut from = 0;
                    while let Some(k) = HELD.iter().position(|w| self.is_word(w)) {
                        let (line, col) = self.here();
                        if k + 1 == from {
                            return Err(Problem::new(line, col, format!("a canvas says what `{}` does once", HELD[k])));
                        }
                        if k < from {
                            return Err(Problem::new(line, col, format!("`{}` goes before `{}`: after what draws a canvas come `pressed`, then `dragged`, then `released`, then `scrolled` (any of them)", HELD[k], HELD[from - 1])));
                        }
                        self.next();
                        let x = self.name(&format!("a name for how far across the pointer is (`{} x, y does`)", HELD[k]))?;
                        self.sym(Sym::Comma)?;
                        let y = self.name("a name for how far down the pointer is")?;
                        // (The wheel: a third name, for how many steps it turned.)
                        let steps = if HELD[k] == "scrolled" {
                            if !self.is_sym(Sym::Comma) {
                                return Err(self.wanted("a third name, for how many steps the wheel turned (`scrolled x, y, steps does`)"));
                            }
                            self.next();
                            Some(self.name("a name for how many steps the wheel turned (`scrolled x, y, steps does`)")?)
                        } else {
                            None
                        };
                        if !self.is_word("does") {
                            return Err(self.wanted(&format!("`does` (`{} x, y{} does`, the lines of it, `end`)", HELD[k], if steps.is_some() { ", steps" } else { "" })));
                        }
                        self.next();
                        let trail = self.line_end()?;
                        let does = self.block()?;
                        held[k] = Some(crate::bravo::ast::Pressed { x, y, steps, does, line, trail });
                        from = k + 1;
                    }
                    Ok((draws, held))
                })();
                self.in_canvas -= 1;
                self.in_window = true;
                let (draws, [pressed, dragged, released, scrolled]) = parsed?;
                self.block_end(word)?;
                StmtKind::Canvas { wide, tall, fills, draws, pressed, dragged, released, scrolled }
            }
            "dialog" | "menu" => {
                let title = self.expr()?;
                *trail = self.line_end()?;
                let body = self.block()?;
                self.block_end(word)?;
                if word == "dialog" { StmtKind::Dialog { title, body } } else { StmtKind::Menu { title, body } }
            }
            "item" => {
                let label = self.expr()?;
                let does = self.does(word, trail)?;
                StmtKind::Item { label, does }
            }
            "field" | "tick" => {
                let label = self.expr()?;
                if !self.is_word("into") {
                    return Err(self.wanted(&format!("`into` and the name in the state that it's kept in (`{} \"Name\" into name`)", word)));
                }
                self.next();
                let into = self.postfix()?;
                // (A field of several lines: a box to write in.)
                let lines = if word == "field" && self.is_word("lines") {
                    self.next();
                    Some(self.whole("how many lines tall it is (`field \"Notes\" into notes lines 8`)")?)
                } else {
                    None
                };
                *trail = self.line_end()?;
                if word == "field" { StmtKind::Field { label, into, lines } } else { StmtKind::Tick { label, into } }
            }
            "slider" => {
                let label = self.expr()?;
                let shape = "`slider \"Speed\" from 0 to 10 into speed`";
                if !self.is_word("from") {
                    return Err(self.wanted(&format!("`from` and the least it can be ({})", shape)));
                }
                self.next();
                let low = self.expr()?;
                if !self.is_word("to") {
                    return Err(self.wanted(&format!("`to` and the most it can be ({})", shape)));
                }
                self.next();
                let high = self.expr()?;
                if !self.is_word("into") {
                    return Err(self.wanted(&format!("`into` and the name in the state that it's kept in ({})", shape)));
                }
                self.next();
                let into = self.postfix()?;
                *trail = self.line_end()?;
                StmtKind::Slider { label, low, high, into }
            }
            _ => {
                *trail = self.line_end()?;
                StmtKind::Space
            }
        })
    }

    /// After an item's `end`: nothing more on the line (a comment there is dropped onto the
    /// next thing by the caller's `leads`).
    fn item_end(&mut self) -> Res<()> {
        match self.peek() {
            Tok::Comment(_) => Ok(()),
            _ => self.newline(),
        }
    }

    fn ty(&mut self) -> Res<TypeExpr> {
        self.deeper()?;
        let (line, _) = self.here();
        let t = match self.peek().clone() {
            Tok::Key(Kw::Maybe) => {
                self.next();
                TypeExpr::Maybe(Box::new(self.ty()?))
            }
            Tok::Name(n) if n == "list" && self.peek2() == &Tok::Key(Kw::Of) => {
                self.next();
                self.next();
                TypeExpr::List(Box::new(self.ty()?))
            }
            Tok::Name(n) if n == "table" && self.peek2() == &Tok::Key(Kw::Of) => {
                self.next();
                self.next();
                let k = self.ty()?;
                self.word("to")?;
                TypeExpr::Table(Box::new(k), Box::new(self.ty()?))
            }
            Tok::Name(n) if n == "any" && matches!(self.peek2(), Tok::TypeName(_)) => {
                self.next();
                TypeExpr::Any(self.type_name("a name for the type")?, line)
            }
            Tok::Name(n) | Tok::TypeName(n) => {
                self.next();
                TypeExpr::Name(n, line)
            }
            _ => return Err(self.wanted("a type (`whole`, `number`, `text`, `truth`, `list of ...`, a record's name...)")),
        };
        self.depth -= 1;
        Ok(t)
    }

    // ---- statements -------------------------------------------------------------------------

    /// Statements up to (not including) what closes the block: `end`, `else`, or a `when`'s
    /// next `is`.
    fn block(&mut self) -> Res<Block> {
        self.deeper()?;
        let mut stmts = Vec::new();
        let tail = loop {
            let mut lead = self.leads()?;
            match self.peek() {
                Tok::Key(Kw::End) => break lead,
                // (What the pointer on a canvas does comes after what draws it.)
                Tok::Name(n) if HELD.contains(&n.as_str()) && self.in_canvas > 0 && matches!(self.peek2(), Tok::Name(_)) => break lead,
                Tok::Key(Kw::Else) | Tok::Key(Kw::Is) => {
                    // Comments standing no further in than the `is` or `else` after them are
                    // about that, not the last words of this block.
                    let col = self.here().1;
                    let mut keep = lead.len();
                    while keep > 0 && self.cols.get(keep - 1).is_some_and(|c| *c <= col) {
                        keep -= 1;
                    }
                    self.spare = lead.split_off(keep);
                    break lead;
                }
                Tok::Eof => return Err(self.wanted("`end`")),
                _ => stmts.push(self.stmt(lead)?),
            }
        };
        self.depth -= 1;
        Ok(Block { stmts, tail })
    }

    fn stmt(&mut self, lead: Vec<Lead>) -> Res<Stmt> {
        let (line, col) = self.here();
        let mut trail = None;
        // `try call else` at a line's end has what to do about a failure under it, down to
        // an `end`. (Any other line that starts with `try` is read as lines usually are.)
        if self.is_kw(Kw::Try) {
            let start = self.at;
            self.next();
            if let Ok(call) = self.postfix() {
                if self.is_kw(Kw::Else) && matches!(self.peek2(), Tok::Newline | Tok::Comment(_) | Tok::Eof) {
                    self.next();
                    let trail = self.line_end()?;
                    let body = self.block()?;
                    self.block_end("try")?;
                    return Ok(Stmt { lead, kind: StmtKind::Try { call, body }, line, trail });
                }
            }
            self.at = start;
        }
        let kind = match self.peek().clone() {
            // (`together` is only this at a line's start with nothing after it; anywhere
            // else it's a name like any other.)
            Tok::Name(n) if n == "together" && matches!(self.peek2(), Tok::Newline | Tok::Comment(_)) => {
                self.next();
                trail = self.line_end()?;
                let in_window = core::mem::replace(&mut self.in_window, false);
                let body = self.block();
                self.in_window = in_window;
                let body = body?;
                self.block_end("together")?;
                StmtKind::Together(body)
            }
            Tok::Name(n) if self.in_window && WIDGETS.contains(&n.as_str()) => self.widget(&n, &mut trail)?,
            Tok::Key(k @ (Kw::Let | Kw::Var)) => {
                self.next();
                let name = self.name("a name")?;
                let ty = if self.eat_sym(Sym::Colon) { Some(self.ty()?) } else { None };
                if !self.is_sym(Sym::Assign) {
                    return Err(Problem::new(line, col, format!("`{}` needs a first value: `{} {} = ...`", name, k.word(), name)));
                }
                self.next();
                let value = self.expr()?;
                trail = self.line_end()?;
                StmtKind::Let { var: k == Kw::Var, name, ty, value }
            }
            Tok::Key(Kw::If) => {
                self.next();
                let mut branches = Vec::new();
                let mut otherwise = None;
                let mut spared: Vec<Lead> = Vec::new();
                loop {
                    let cond = if self.eat_kw(Kw::Have) {
                        let name = self.name("a name for the value")?;
                        self.sym(Sym::Assign)?;
                        Cond::Have { name, value: self.expr()? }
                    } else {
                        Cond::Expr(self.expr()?)
                    };
                    self.kw(Kw::Then)?;
                    let note = self.line_end()?;
                    let mut body = self.block()?;
                    let after = core::mem::take(&mut self.spare);
                    if branches.is_empty() {
                        trail = note;
                    } else {
                        noted(&mut body, core::mem::take(&mut spared), note);
                    }
                    branches.push((cond, body));
                    if self.eat_kw(Kw::Else) {
                        if self.eat_kw(Kw::If) {
                            spared = after;
                            continue;
                        }
                        let note = self.line_end()?;
                        let mut body = self.block()?;
                        noted(&mut body, after, note);
                        otherwise = Some(body);
                    }
                    break;
                }
                self.block_end("if")?;
                StmtKind::If { branches, otherwise }
            }
            Tok::Key(Kw::While) => {
                self.next();
                let cond = self.expr()?;
                trail = self.line_end()?;
                let body = self.block()?;
                self.block_end("while")?;
                StmtKind::While { cond, body }
            }
            Tok::Key(Kw::Repeat) => {
                self.next();
                let count = self.expr()?;
                self.word("times")?;
                trail = self.line_end()?;
                let body = self.block()?;
                self.block_end("repeat")?;
                StmtKind::Repeat { count, body }
            }
            Tok::Key(Kw::For) => {
                self.next();
                if self.eat_kw(Kw::Each) {
                    let change = self.eat_kw(Kw::Change);
                    let name = self.name("a name for each one")?;
                    let second = if self.eat_sym(Sym::Comma) { Some(self.name("a name for the value")?) } else { None };
                    self.kw(Kw::In)?;
                    let over = self.expr()?;
                    trail = self.line_end()?;
                    let body = self.block()?;
                    self.block_end("for")?;
                    StmtKind::ForEach { change, name, second, over, body }
                } else {
                    let name = self.name("`each`, or a name to count with")?;
                    self.word("from")?;
                    let from = self.expr()?;
                    self.word("to")?;
                    let to = self.expr()?;
                    let step = if self.is_word("step") {
                        self.next();
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    trail = self.line_end()?;
                    let body = self.block()?;
                    self.block_end("for")?;
                    StmtKind::ForRange { name, from, to, step, body }
                }
            }
            Tok::Key(Kw::When) => {
                self.next();
                let subject = self.expr()?;
                trail = self.line_end()?;
                let mut arms = Vec::new();
                let mut otherwise = None;
                loop {
                    let mut lead = core::mem::take(&mut self.spare);
                    lead.extend(self.leads()?);
                    let (line, _) = self.here();
                    if self.eat_kw(Kw::Is) {
                        let mut patterns = Vec::new();
                        loop {
                            patterns.push(self.pattern()?);
                            if !self.eat_sym(Sym::Comma) {
                                break;
                            }
                        }
                        let trail = self.line_end()?;
                        arms.push(Arm { lead, patterns, body: self.block()?, line, trail });
                    } else if self.eat_kw(Kw::Else) {
                        let note = self.line_end()?;
                        let mut body = self.block()?;
                        noted(&mut body, lead, note);
                        otherwise = Some(body);
                        break;
                    } else if self.is_kw(Kw::End) {
                        break;
                    } else {
                        return Err(self.wanted("`is`, `else` or `end`"));
                    }
                }
                self.block_end("when")?;
                StmtKind::When { subject, arms, otherwise }
            }
            Tok::Key(Kw::Return) => {
                self.next();
                let value = if matches!(self.peek(), Tok::Newline | Tok::Comment(_) | Tok::Eof) { None } else { Some(self.expr()?) };
                trail = self.line_end()?;
                StmtKind::Return(value)
            }
            Tok::Key(Kw::Leave) => {
                self.next();
                trail = self.line_end()?;
                StmtKind::Leave
            }
            Tok::Key(Kw::Skip) => {
                self.next();
                trail = self.line_end()?;
                StmtKind::Skip
            }
            Tok::Key(Kw::Show) => {
                self.next();
                let e = self.expr()?;
                trail = self.line_end()?;
                StmtKind::Show(e)
            }
            Tok::Key(Kw::Fail) => {
                self.next();
                let e = self.expr()?;
                trail = self.line_end()?;
                StmtKind::Fail(e)
            }
            Tok::Key(Kw::Function | Kw::Record | Kw::Choice) => {
                return Err(Problem::new(line, col, "functions, records and choices are written outside other functions (is an `end` missing above?)"));
            }
            _ => {
                let e = self.expr()?;
                if self.eat_sym(Sym::Assign) {
                    let value = self.expr()?;
                    trail = self.line_end()?;
                    StmtKind::Assign { place: e, value }
                } else {
                    let is_call = |e: &Expr| matches!(e.kind, ExprKind::Call { .. });
                    let ok = is_call(&e) || matches!(&e.kind, ExprKind::Try(inner, _) if is_call(inner));
                    // (One of the things on a screen, where there's no screen.)
                    if let ExprKind::Name(n) = &e.kind {
                        if WIDGETS.contains(&n.as_str()) && matches!(self.peek(), Tok::Text(_) | Tok::Newline | Tok::Comment(_) | Tok::Eof) {
                            return Err(Problem::new(line, col, format!("`{}` is something on the screen: it goes in an app's window (between `window \"Title\"` and its `end`), and not in what a button does", n)));
                        }
                    }
                    if !ok {
                        return Err(Problem::new(line, col, "this line doesn't do anything: a statement sets something (`x = ...`), calls a function, or starts with a word such as `let`, `if`, `show`"));
                    }
                    trail = self.line_end()?;
                    StmtKind::Call(e)
                }
            }
        };
        Ok(Stmt { lead, kind, line, trail })
    }

    /// The `end` that closes a block statement, and the rest of its line.
    fn block_end(&mut self, what: &str) -> Res<()> {
        if !self.eat_kw(Kw::End) {
            return Err(self.wanted(&format!("`end` (to close the `{}`)", what)));
        }
        match self.peek() {
            Tok::Comment(_) => Ok(()),
            _ => self.newline(),
        }
    }

    fn pattern(&mut self) -> Res<Pattern> {
        let (line, _) = self.here();
        let start = self.at;
        match self.next() {
            Tok::Name(name) => {
                let mut bindings = Vec::new();
                if self.eat_sym(Sym::LParen) {
                    loop {
                        bindings.push(self.name("a name for what the case holds")?);
                        if !self.eat_sym(Sym::Comma) {
                            break;
                        }
                    }
                    self.sym(Sym::RParen)?;
                }
                Ok(Pattern::Case { name, bindings, line })
            }
            Tok::Whole(v, raw) => Ok(Pattern::Whole(v, raw)),
            Tok::Sym(Sym::Minus) => match self.next() {
                Tok::Whole(v, raw) => Ok(Pattern::Whole(-v, format!("-{}", raw))),
                _ => Err(Problem::new(line, 1, "after `-` here comes a whole number")),
            },
            Tok::Text(parts) => match parts.as_slice() {
                [TextPart::Lit(s)] => Ok(Pattern::Text(s.clone())),
                _ => Err(Problem::new(line, 1, "a text to match can't have `{...}` in it")),
            },
            Tok::Key(Kw::True) => Ok(Pattern::Truth(true)),
            Tok::Key(Kw::False) => Ok(Pattern::Truth(false)),
            _ => {
                self.at = start;
                Err(self.wanted("a case's name, a whole number, a text, `true` or `false`"))
            }
        }
    }

    // ---- expressions ------------------------------------------------------------------------

    pub fn expr(&mut self) -> Res<Expr> {
        self.deeper()?;
        let left = self.binary(1)?;
        // `maybe or else fallback`: the loosest of all.
        let e = if self.is_kw(Kw::Or) && self.peek2() == &Tok::Key(Kw::Else) {
            self.next();
            self.next();
            let right = self.binary(1)?;
            let (line, col) = (left.line, left.col);
            Expr { kind: ExprKind::OrElse(Box::new(left), Box::new(right)), line, col }
        } else {
            left
        };
        self.depth -= 1;
        Ok(e)
    }

    /// Two-sided operations at least as strong as `least`. (A row of them, `a + b + c`, makes
    /// a tree as deep as the row is long, so each counts towards how deep things may go.)
    fn binary(&mut self, least: u8) -> Res<Expr> {
        let before = self.depth;
        let e = self.row(least);
        self.depth = before;
        e
    }
    fn row(&mut self, least: u8) -> Res<Expr> {
        let mut left = if least <= 3 && self.is_kw(Kw::Not) {
            // `not` reaches over a whole comparison: `not a is b`.
            let (line, col) = self.here();
            self.next();
            self.deeper()?;
            let inner = self.binary(3)?;
            self.depth -= 1;
            Expr { kind: ExprKind::Unary(UnOp::Not, Box::new(inner)), line, col }
        } else {
            self.unary()?
        };
        loop {
            let op = match self.peek() {
                Tok::Key(Kw::Or) if self.peek2() != &Tok::Key(Kw::Else) => BinOp::Or,
                Tok::Key(Kw::And) => BinOp::And,
                Tok::Key(Kw::Is) => BinOp::Is,
                Tok::Sym(Sym::Lt) => BinOp::Lt,
                Tok::Sym(Sym::Le) => BinOp::Le,
                Tok::Sym(Sym::Gt) => BinOp::Gt,
                Tok::Sym(Sym::Ge) => BinOp::Ge,
                Tok::Sym(Sym::Amp) => BinOp::Join,
                Tok::Sym(Sym::Plus) => BinOp::Add,
                Tok::Sym(Sym::Minus) => BinOp::Sub,
                Tok::Sym(Sym::Star) => BinOp::Mul,
                Tok::Sym(Sym::Slash) => BinOp::Div,
                Tok::Key(Kw::Div) => BinOp::WholeDiv,
                Tok::Key(Kw::Mod) => BinOp::Mod,
                _ => return Ok(left),
            };
            let strength = op.strength();
            if strength < least {
                return Ok(left);
            }
            let (line, col) = self.here();
            self.next();
            let op = if op == BinOp::Is && self.eat_kw(Kw::Not) { BinOp::IsNot } else { op };
            self.deeper()?;
            // (Comparisons don't chain: `a < b < c` isn't allowed.)
            let right = self.binary(strength + 1)?;
            self.depth -= 1;
            if strength == 4 && matches!(self.peek(), Tok::Key(Kw::Is) | Tok::Sym(Sym::Lt | Sym::Le | Sym::Gt | Sym::Ge)) {
                return Err(Problem::new(line, col, "comparisons can't be chained: join two with `and`"));
            }
            let (line, col) = (left.line, left.col);
            left = Expr { kind: ExprKind::Binary(op, Box::new(left), Box::new(right)), line, col };
            self.deeper()?;
        }
    }

    fn unary(&mut self) -> Res<Expr> {
        let (line, col) = self.here();
        match self.peek() {
            Tok::Sym(Sym::Minus) => {
                self.next();
                self.deeper()?;
                let inner = self.unary()?;
                self.depth -= 1;
                Ok(Expr { kind: ExprKind::Unary(UnOp::Neg, Box::new(inner)), line, col })
            }
            Tok::Key(Kw::Not) => {
                self.next();
                self.deeper()?;
                let inner = self.unary()?;
                self.depth -= 1;
                Ok(Expr { kind: ExprKind::Unary(UnOp::Not, Box::new(inner)), line, col })
            }
            Tok::Key(Kw::Try) => {
                self.next();
                let inner = self.postfix()?;
                let fallback = if self.eat_kw(Kw::Else) { Some(Box::new(self.expr()?)) } else { None };
                Ok(Expr { kind: ExprKind::Try(Box::new(inner), fallback), line, col })
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Res<Expr> {
        let before = self.depth;
        let e = self.chain();
        self.depth = before;
        e
    }
    /// A value and the `.field`s and `[item]`s after it.
    fn chain(&mut self) -> Res<Expr> {
        let mut e = self.primary()?;
        loop {
            let (line, col) = (e.line, e.col);
            self.deeper()?;
            if self.eat_sym(Sym::Dot) {
                let field = self.name("a field's name")?;
                e = Expr { kind: ExprKind::Field(Box::new(e), field), line, col };
            } else if self.eat_sym(Sym::LBracket) {
                let index = self.expr()?;
                self.sym(Sym::RBracket)?;
                e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(index)), line, col };
            } else {
                return Ok(e);
            }
        }
    }

    /// The comments standing here, inside brackets.
    fn notes(&mut self) -> Res<Vec<String>> {
        let mut out = Vec::new();
        while let Tok::Comment(c) = self.peek().clone() {
            if self.in_text {
                let (line, col) = self.here();
                return Err(Problem::new(line, col, "a comment can't go inside a text's `{...}`"));
            }
            self.next();
            out.push(c);
        }
        Ok(out)
    }

    /// Things in brackets with commas between, up to `close` (which is taken too): `one`
    /// reads each. A comma may follow the last. Comments on the lines above a thing, at the
    /// end of its line, and below the last one are kept with it.
    fn listed<T>(&mut self, close: Sym, mut one: impl FnMut(&mut Self) -> Res<(T, Expr)>) -> Res<Vec<(T, Expr)>> {
        fn below(e: &mut Expr, notes: Vec<String>) {
            if let ExprKind::Noted { below, .. } = &mut e.kind {
                below.extend(notes);
            } else {
                let (line, col) = (e.line, e.col);
                let value = core::mem::replace(e, Expr { kind: ExprKind::Nothing, line, col });
                *e = Expr { kind: ExprKind::Noted { before: Vec::new(), value: Box::new(value), after: None, below: notes }, line, col };
            }
        }
        let mut out: Vec<(T, Expr)> = Vec::new();
        loop {
            let (line, col) = self.here();
            let before = self.notes()?;
            if self.is_sym(close) {
                match out.last_mut() {
                    Some(last) if !before.is_empty() => below(&mut last.1, before),
                    None if !before.is_empty() => return Err(Problem::new(line, col, "a comment can't be all there is inside brackets: put it on the line above")),
                    _ => {}
                }
                break;
            }
            let (label, value) = one(self)?;
            let more = self.eat_sym(Sym::Comma);
            // A comment on the same line belongs to what was just read.
            let after = match self.peek() {
                Tok::Comment(c) if self.at > 0 && self.toks[self.at].line == self.toks[self.at - 1].line => Some(c.clone()),
                _ => None,
            };
            if after.is_some() {
                if self.in_text {
                    let (line, col) = self.here();
                    return Err(Problem::new(line, col, "a comment can't go inside a text's `{...}`"));
                }
                self.next();
            }
            let value = if before.is_empty() && after.is_none() {
                value
            } else {
                let (line, col) = (value.line, value.col);
                Expr { kind: ExprKind::Noted { before, value: Box::new(value), after, below: Vec::new() }, line, col }
            };
            out.push((label, value));
            if !more {
                let last = self.notes()?;
                if !last.is_empty() {
                    below(&mut out.last_mut().unwrap().1, last);
                }
                break;
            }
        }
        self.sym(close)?;
        Ok(out)
    }

    fn primary(&mut self) -> Res<Expr> {
        let (line, col) = self.here();
        let start = self.at;
        let kind = match self.next() {
            Tok::Whole(v, raw) => ExprKind::Whole(v, raw),
            Tok::Number(v, raw) => ExprKind::Number(v, raw),
            Tok::Key(Kw::True) => ExprKind::Truth(true),
            Tok::Key(Kw::False) => ExprKind::Truth(false),
            Tok::Key(Kw::Nothing) => ExprKind::Nothing,
            Tok::Text(parts) => {
                let mut pieces = Vec::new();
                for p in parts {
                    pieces.push(match p {
                        TextPart::Lit(s) => TextPiece::Lit(s),
                        TextPart::Code(code, line, col) => TextPiece::Code(Box::new(inside_text(&code, line, col, self.depth)?)),
                    });
                }
                ExprKind::Text(pieces)
            }
            // A question asked of a list. (`from` is a name like any other unless a name
            // and `in` follow it.)
            Tok::Name(word) if word == "from" && matches!(self.peek(), Tok::Name(_)) && matches!(self.peek2(), Tok::Key(Kw::In)) => {
                self.deeper()?;
                let name = self.name("a name for each one")?;
                self.kw(Kw::In)?;
                let over = Box::new(self.expr()?);
                let part = |p: &mut Self, word: &str, second: Option<&str>| -> Res<Option<Box<Expr>>> {
                    if !p.is_word(word) {
                        return Ok(None);
                    }
                    p.next();
                    if let Some(second) = second {
                        p.word(second)?;
                    }
                    Ok(Some(Box::new(p.expr()?)))
                };
                let filter = part(self, "where", None)?;
                let sort = part(self, "sort", Some("by"))?;
                let select = part(self, "select", None)?;
                // (Said in another order, or twice.)
                for word in ["where", "sort", "select"] {
                    if self.is_word(word) {
                        let (line, col) = self.here();
                        return Err(Problem::new(line, col, format!("a question's parts come once each and in this order: `from x in list`, `where ...`, `sort by ...`, `select ...` (`{}` is out of place here)", word)));
                    }
                }
                self.depth -= 1;
                ExprKind::From { name, over, filter, sort, select }
            }
            Tok::Name(name) => {
                if self.eat_sym(Sym::LParen) {
                    let args = self.listed(Sym::RParen, |p| Ok((p.eat_kw(Kw::Change), p.expr()?)))?;
                    let args = args.into_iter().map(|(change, value)| Arg { change, value }).collect();
                    ExprKind::Call { name, args }
                } else {
                    ExprKind::Name(name)
                }
            }
            Tok::TypeName(ty) => {
                if !self.eat_sym(Sym::LParen) {
                    return Err(Problem::new(line, col, format!("`{}` is a type: to make one write `{}(field: value, ...)`", ty, ty)));
                }
                let fields = self.listed(Sym::RParen, |p| {
                    let f = p.name("a field's name")?;
                    if !p.eat_sym(Sym::Colon) {
                        return Err(Problem::new(line, col, format!("each value for a `{}` is given with its field's name: `{}: ...`", ty, f)));
                    }
                    Ok((f, p.expr()?))
                })?;
                ExprKind::Construct { ty, fields }
            }
            Tok::Sym(Sym::LParen) => {
                let inner = self.expr()?;
                self.sym(Sym::RParen)?;
                ExprKind::Paren(Box::new(inner))
            }
            Tok::Sym(Sym::LBracket) => {
                if self.eat_sym(Sym::Colon) {
                    self.sym(Sym::RBracket)?;
                    ExprKind::Table(Vec::new())
                } else {
                    // A list's items, or a table's keys and values.
                    let found = self.listed(Sym::RBracket, |p| {
                        let first = p.expr()?;
                        if p.eat_sym(Sym::Colon) { Ok((Some(first), p.expr()?)) } else { Ok((None, first)) }
                    })?;
                    if found.iter().all(|f| f.0.is_none()) {
                        ExprKind::List(found.into_iter().map(|f| f.1).collect())
                    } else if found.iter().all(|f| f.0.is_some()) {
                        ExprKind::Table(found.into_iter().filter_map(|(k, v)| k.map(|k| (k, v))).collect())
                    } else {
                        return Err(Problem::new(line, col, "either everything in these brackets has a key (`key: value`, a table), or nothing has (a list)"));
                    }
                }
            }
            _ => {
                self.at = start;
                return Err(self.wanted("a value"));
            }
        };
        Ok(Expr { kind, line, col })
    }
}
