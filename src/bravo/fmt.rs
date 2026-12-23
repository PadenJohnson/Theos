//! Bravo's one standard form: a program's tree written out again.
//!
//! Four spaces a level, one space round two-sided signs, a blank line between functions,
//! records and choices, never two blank lines running; comments stay where they were. A
//! statement is one line, unless that line would be wider than a hundred letters or there
//! are comments inside its brackets: then what's in the brackets goes one thing to a line. Since
//! every program has exactly one such form, a tool that shows it as blocks can turn its
//! blocks back into text and lose nothing.

use alloc::format;
use alloc::string::String;

use super::ast::*;

pub fn program(p: &Program) -> String {
    let mut w = Writer { out: String::new() };
    for (k, item) in p.items.iter().enumerate() {
        // A blank line before everything but the first thing; two constants in a row only if
        // the writer left one.
        // (Likewise two `use` lines.)
        let uses = |k: &ItemKind| matches!(k, ItemKind::Use { .. } | ItemKind::UseFile { .. });
        let alike = |a: &ItemKind, b: &ItemKind| matches!((a, b), (ItemKind::Constant { .. }, ItemKind::Constant { .. })) || (uses(a) && uses(b));
        let both_constants = k > 0 && alike(&item.kind, &p.items[k - 1].kind);
        let wrote_blank = item.lead.contains(&Lead::Blank);
        if k > 0 && (!both_constants || wrote_blank) {
            w.out.push('\n');
        }
        w.leads(&item.lead, 0, false);
        w.item(item);
    }
    if p.tail.iter().any(|l| matches!(l, Lead::Comment(_))) {
        if !p.items.is_empty() {
            w.out.push('\n');
        }
        w.leads(&p.tail, 0, false);
    }
    w.out
}

/// An expression alone, in the standard form.
pub fn expr(e: &Expr) -> String {
    show(e, 0)
}

struct Writer {
    out: String,
}

fn ty(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Name(n, _) => n.clone(),
        TypeExpr::Any(n, _) => format!("any {}", n),
        TypeExpr::List(t) => format!("list of {}", ty(t)),
        TypeExpr::Table(k, v) => format!("table of {} to {}", ty(k), ty(v)),
        TypeExpr::Maybe(t) => format!("maybe {}", ty(t)),
    }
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

/// How tightly an expression holds together (an operation's own strength; 9 for what needs
/// no brackets anywhere).
fn strength(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::OrElse(..) => 0,
        ExprKind::From { .. } => 0,
        ExprKind::Try(_, Some(_)) => 0,
        ExprKind::Binary(op, ..) => op.strength(),
        ExprKind::Unary(UnOp::Not, _) => 3,
        ExprKind::Unary(UnOp::Neg, _) | ExprKind::Try(_, None) => 8,
        ExprKind::Noted { value, .. } => strength(value),
        _ => 9,
    }
}

/// Lines up to this wide stay whole; a wider one is spread out at its brackets.
const WIDE: usize = 100;

fn pad(level: usize) -> String {
    "    ".repeat(level)
}

fn comment(c: &str) -> String {
    if c.is_empty() { String::from("--") } else { format!("-- {}", c) }
}

/// `e` on one line (unless comments inside its brackets need lines of their own).
fn show(e: &Expr, least: u8) -> String {
    flow(e, least, 0, false)
}

/// Things in brackets: in a row on one line; or, if any has a comment beside it or `spread`
/// says so, one to a line, a level in from `level`, each with a comma after it.
fn row(open: &str, close: &str, items: &[(String, &Expr)], level: usize, spread: bool) -> String {
    let noted = items.iter().any(|(_, e)| matches!(e.kind, ExprKind::Noted { .. }));
    if items.is_empty() || !(spread || noted) {
        let parts: alloc::vec::Vec<String> = items.iter().map(|(label, e)| format!("{}{}", label, flow(e, 0, level, false))).collect();
        return format!("{}{}{}", open, parts.join(", "), close);
    }
    let inner = pad(level + 1);
    let mut out = format!("{}\n", open);
    for (label, e) in items {
        let (before, value, after, below): (&[String], &Expr, Option<&String>, &[String]) = match &e.kind {
            ExprKind::Noted { before, value, after, below } => (before, value, after.as_ref(), below),
            _ => (&[], e, None, &[]),
        };
        for c in before {
            out.push_str(&format!("{}{}\n", inner, comment(c)));
        }
        // Something still too wide for its line is spread out in its turn.
        let mut one = flow(value, 0, level + 1, false);
        if !one.contains('\n') && inner.len() + label.chars().count() + one.chars().count() + 1 > WIDE {
            one = flow(value, 0, level + 1, true);
        }
        out.push_str(&format!("{}{}{},", inner, label, one));
        if let Some(c) = after {
            out.push_str(&format!("  {}", comment(c)));
        }
        out.push('\n');
        for c in below {
            out.push_str(&format!("{}{}\n", inner, comment(c)));
        }
    }
    out.push_str(&pad(level));
    out.push_str(close);
    out
}

/// `e` written out, in brackets if it holds together less tightly than `least`. `level` is
/// how far in the line it starts on is; `spread`: if it's something in brackets, one thing
/// to a line.
fn flow(e: &Expr, least: u8, level: usize, spread: bool) -> String {
    let own = strength(e);
    let go = |e: &Expr, least: u8| flow(e, least, level, false);
    let s = match &e.kind {
        ExprKind::Whole(_, raw) | ExprKind::Number(_, raw) => raw.clone(),
        ExprKind::Truth(b) => String::from(if *b { "true" } else { "false" }),
        ExprKind::Nothing => String::from("nothing"),
        ExprKind::Text(pieces) => {
            let mut out = String::from("\"");
            for p in pieces {
                match p {
                    TextPiece::Lit(s) => quoted(s, &mut out),
                    TextPiece::Code(e) => {
                        out.push('{');
                        out.push_str(&go(e, 0));
                        out.push('}');
                    }
                }
            }
            out.push('"');
            out
        }
        ExprKind::Name(n) => n.clone(),
        ExprKind::Call { name, args } => {
            let items: alloc::vec::Vec<(String, &Expr)> = args.iter().map(|a| (String::from(if a.change { "change " } else { "" }), &a.value)).collect();
            row(&format!("{}(", name), ")", &items, level, spread)
        }
        ExprKind::Construct { ty, fields } => {
            let items: alloc::vec::Vec<(String, &Expr)> = fields.iter().map(|(n, v)| (format!("{}: ", n), v)).collect();
            row(&format!("{}(", ty), ")", &items, level, spread)
        }
        ExprKind::Field(inner, name) => format!("{}.{}", go(inner, 9), name),
        ExprKind::Index(inner, index) => format!("{}[{}]", go(inner, 9), go(index, 0)),
        ExprKind::List(items) => {
            let items: alloc::vec::Vec<(String, &Expr)> = items.iter().map(|i| (String::new(), i)).collect();
            row("[", "]", &items, level, spread)
        }
        ExprKind::Table(pairs) if pairs.is_empty() => String::from("[:]"),
        ExprKind::Table(pairs) => {
            let items: alloc::vec::Vec<(String, &Expr)> = pairs.iter().map(|(k, v)| (format!("{}: ", go(k, 0)), v)).collect();
            row("[", "]", &items, level, spread)
        }
        ExprKind::Unary(UnOp::Neg, inner) => {
            // (Two minus signs in a row would start a comment.)
            let s = go(inner, 8);
            if s.starts_with('-') { format!("-({})", s) } else { format!("-{}", s) }
        }
        ExprKind::Unary(UnOp::Not, inner) => format!("not {}", go(inner, 3)),
        ExprKind::Binary(op, l, r) => {
            // Comparisons don't chain, so both their sides are tighter than they are.
            let left = if own == 4 { own + 1 } else { own };
            format!("{} {} {}", go(l, left), op.text(), go(r, own + 1))
        }
        ExprKind::OrElse(l, r) => format!("{} or else {}", go(l, 1), go(r, 1)),
        ExprKind::Try(inner, None) => format!("try {}", flow(inner, 9, level, spread)),
        ExprKind::Try(inner, Some(fallback)) => format!("try {} else {}", go(inner, 9), go(fallback, 0)),
        ExprKind::From { name, over, filter, sort, select } => {
            let mut out = format!("from {} in {}", name, go(over, 1));
            for (word, part) in [("where", filter), ("sort by", sort), ("select", select)] {
                if let Some(part) = part {
                    out.push_str(&format!(" {} {}", word, go(part, 1)));
                }
            }
            out
        }
        // A question in brackets that's too wide for its line: a part to a line.
        ExprKind::Paren(inner) if spread && matches!(inner.kind, ExprKind::From { .. }) => {
            let ExprKind::From { name, over, filter, sort, select } = &inner.kind else { return String::new() };
            let inside = pad(level + 1);
            let mut out = format!("(\n{}from {} in {}\n", inside, name, flow(over, 1, level + 1, false));
            for (word, part) in [("where", filter), ("sort by", sort), ("select", select)] {
                if let Some(part) = part {
                    out.push_str(&format!("{}{} {}\n", inside, word, flow(part, 1, level + 1, false)));
                }
            }
            out.push_str(&pad(level));
            out.push(')');
            return out;
        }
        ExprKind::Paren(inner) => return format!("({})", go(inner, 0)),
        // (Its comments are written by the brackets it stands in.)
        ExprKind::Noted { value, .. } => return flow(value, least, level, spread),
    };
    if own < least { format!("({})", s) } else { s }
}

impl Writer {
    fn indent(&mut self, level: usize) {
        for _ in 0..level {
            self.out.push_str("    ");
        }
    }

    fn line(&mut self, level: usize, text: &str, trail: &Option<String>) {
        self.indent(level);
        self.out.push_str(text);
        if let Some(c) = trail {
            self.out.push_str("  ");
            self.out.push_str(&comment(c));
        }
        self.out.push('\n');
    }

    /// A line of `before`, a value and `after`: the value spread out at its brackets if
    /// the line would be too wide otherwise.
    fn with(&mut self, level: usize, before: &str, e: &Expr, after: &str, trail: &Option<String>) {
        let mut text = flow(e, 0, level, false);
        if !text.contains('\n') && level * 4 + before.chars().count() + text.chars().count() + after.chars().count() > WIDE {
            text = flow(e, 0, level, true);
        }
        self.line(level, &format!("{}{}{}", before, text, after), trail);
    }

    /// Comments and blank lines: never two blank lines running, and none where a block
    /// starts (`first`) or ends (the caller trims those).
    fn leads(&mut self, leads: &[Lead], level: usize, first: bool) {
        let mut blank = first || self.out.is_empty() || self.out.ends_with("\n\n");
        for l in leads {
            match l {
                Lead::Blank => {
                    if !blank {
                        self.out.push('\n');
                        blank = true;
                    }
                }
                Lead::Comment(c) => {
                    self.indent(level);
                    self.out.push_str(&comment(c));
                    self.out.push('\n');
                    blank = false;
                }
            }
        }
    }

    /// What's left in a block after its last statement: comments, without the blank lines
    /// after the last of them.
    fn tail(&mut self, tail: &[Lead], level: usize, first: bool) {
        let last = tail.iter().rposition(|l| matches!(l, Lead::Comment(_))).map_or(0, |k| k + 1);
        self.leads(&tail[..last], level, first);
    }

    fn item(&mut self, item: &Item) {
        match &item.kind {
            ItemKind::Use { name } => self.line(0, &format!("use {}", name), &item.trail),
            ItemKind::UseFile { name } => {
                let mut words = String::from("use \"");
                quoted(name, &mut words);
                words.push('"');
                self.line(0, &words, &item.trail);
            }
            ItemKind::Constant { name, ty: t, value } => {
                let t = t.as_ref().map(|t| format!(": {}", ty(t))).unwrap_or_default();
                self.with(0, &format!("let {}{} = ", name, t), value, "", &item.trail);
            }
            ItemKind::Record(r) => {
                self.line(0, &format!("record {}", r.name), &item.trail);
                for (k, f) in r.fields.iter().enumerate() {
                    self.leads(&f.lead, 1, k == 0);
                    match &f.default {
                        Some(d) => self.with(1, &format!("{}: {} = ", f.name, ty(&f.ty)), d, "", &f.trail),
                        None => self.line(1, &format!("{}: {}", f.name, ty(&f.ty)), &f.trail),
                    }
                }
                self.tail(&r.tail, 1, r.fields.is_empty());
                self.out.push_str("end\n");
            }
            ItemKind::Choice(c) => {
                self.line(0, &format!("choice {}", c.name), &item.trail);
                for (k, case) in c.cases.iter().enumerate() {
                    self.leads(&case.lead, 1, k == 0);
                    let fields = if case.fields.is_empty() {
                        String::new()
                    } else {
                        let f: alloc::vec::Vec<String> = case.fields.iter().map(|(n, t)| format!("{}: {}", n, ty(t))).collect();
                        format!("({})", f.join(", "))
                    };
                    self.line(1, &format!("{}{}", case.name, fields), &case.trail);
                }
                self.tail(&c.tail, 1, c.cases.is_empty());
                self.out.push_str("end\n");
            }
            ItemKind::App { name } => {
                let mut words = String::from("app \"");
                quoted(name, &mut words);
                words.push('"');
                self.line(0, &words, &item.trail);
            }
            ItemKind::State { fields, tail } => {
                self.line(0, "state", &item.trail);
                for (k, f) in fields.iter().enumerate() {
                    self.leads(&f.lead, 1, k == 0);
                    let fresh = if f.fresh { "fresh " } else { "" };
                    match &f.default {
                        Some(d) => self.with(1, &format!("{}{}: {} = ", fresh, f.name, ty(&f.ty)), d, "", &f.trail),
                        None => self.line(1, &format!("{}{}: {}", fresh, f.name, ty(&f.ty)), &f.trail),
                    }
                }
                self.tail(tail, 1, fields.is_empty());
                self.out.push_str("end\n");
            }
            ItemKind::Window { title, size, when, body } => {
                let mut size = size.as_ref().map(|(w, h)| format!(" size {} by {}", w.1, h.1)).unwrap_or_default();
                if let Some(when) = when {
                    size.push_str(&format!(" when {}", flow(when, 0, 0, false)));
                }
                self.with(0, "window ", title, &size, &item.trail);
                self.block(body, 1);
                self.out.push_str("end\n");
            }
            ItemKind::Function(f) => {
                let params: alloc::vec::Vec<String> = f.params.iter().map(|p| format!("{}{}: {}", if p.change { "change " } else { "" }, p.name, ty(&p.ty))).collect();
                let returns = f.returns.as_ref().map(|t| format!(" returns {}", ty(t))).unwrap_or_default();
                let can_fail = if f.can_fail { " can fail" } else { "" };
                self.line(0, &format!("function {}({}){}{}", f.name, params.join(", "), returns, can_fail), &item.trail);
                self.block(&f.body, 1);
                self.out.push_str("end\n");
            }
        }
    }

    fn block(&mut self, b: &Block, level: usize) {
        for (k, s) in b.stmts.iter().enumerate() {
            self.leads(&s.lead, level, k == 0);
            self.stmt(s, level);
        }
        self.tail(&b.tail, level, b.stmts.is_empty());
    }

    fn stmt(&mut self, s: &Stmt, level: usize) {
        let end = |w: &mut Writer| w.line(level, "end", &None);
        match &s.kind {
            StmtKind::Let { var, name, ty: t, value } => {
                let t = t.as_ref().map(|t| format!(": {}", ty(t))).unwrap_or_default();
                self.with(level, &format!("{} {}{} = ", if *var { "var" } else { "let" }, name, t), value, "", &s.trail);
            }
            StmtKind::Assign { place, value } => self.with(level, &format!("{} = ", flow(place, 9, level, false)), value, "", &s.trail),
            StmtKind::If { branches, otherwise } => {
                for (k, (cond, body)) in branches.iter().enumerate() {
                    let cond = match cond {
                        Cond::Expr(e) => flow(e, 0, level, false),
                        Cond::Have { name, value } => format!("have {} = {}", name, flow(value, 0, level, false)),
                    };
                    let head = format!("{} {} then", if k == 0 { "if" } else { "else if" }, cond);
                    self.line(level, &head, if k == 0 { &s.trail } else { &None });
                    self.block(body, level + 1);
                }
                if let Some(body) = otherwise {
                    self.line(level, "else", &None);
                    self.block(body, level + 1);
                }
                end(self);
            }
            StmtKind::While { cond, body } => {
                self.line(level, &format!("while {}", flow(cond, 0, level, false)), &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::Repeat { count, body } => {
                self.line(level, &format!("repeat {} times", flow(count, 0, level, false)), &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::ForEach { change, name, second, over, body } => {
                let second = second.as_ref().map(|n| format!(", {}", n)).unwrap_or_default();
                self.with(level, &format!("for each {}{}{} in ", if *change { "change " } else { "" }, name, second), over, "", &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::ForRange { name, from, to, step, body } => {
                let step = step.as_ref().map(|e| format!(" step {}", flow(e, 0, level, false))).unwrap_or_default();
                self.line(level, &format!("for {} from {} to {}{}", name, flow(from, 0, level, false), flow(to, 0, level, false), step), &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::When { subject, arms, otherwise } => {
                self.line(level, &format!("when {}", flow(subject, 0, level, false)), &s.trail);
                for (k, arm) in arms.iter().enumerate() {
                    self.leads(&arm.lead, level + 1, k == 0);
                    let patterns: alloc::vec::Vec<String> = arm
                        .patterns
                        .iter()
                        .map(|p| match p {
                            Pattern::Case { name, bindings, .. } if bindings.is_empty() => name.clone(),
                            Pattern::Case { name, bindings, .. } => format!("{}({})", name, bindings.join(", ")),
                            Pattern::Whole(_, raw) => raw.clone(),
                            Pattern::Text(t) => {
                                let mut out = String::from("\"");
                                quoted(t, &mut out);
                                out.push('"');
                                out
                            }
                            Pattern::Truth(b) => String::from(if *b { "true" } else { "false" }),
                        })
                        .collect();
                    self.line(level + 1, &format!("is {}", patterns.join(", ")), &arm.trail);
                    self.block(&arm.body, level + 2);
                }
                if let Some(body) = otherwise {
                    self.line(level + 1, "else", &None);
                    self.block(body, level + 2);
                }
                end(self);
            }
            StmtKind::Return(None) => self.line(level, "return", &s.trail),
            StmtKind::Return(Some(e)) => self.with(level, "return ", e, "", &s.trail),
            StmtKind::Leave => self.line(level, "leave", &s.trail),
            StmtKind::Skip => self.line(level, "skip", &s.trail),
            StmtKind::Show(e) => self.with(level, "show ", e, "", &s.trail),
            StmtKind::Fail(e) => self.with(level, "fail ", e, "", &s.trail),
            StmtKind::Call(e) => self.with(level, "", e, "", &s.trail),
            StmtKind::Try { call, body } => {
                self.with(level, "try ", call, " else", &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::Together(body) => {
                self.line(level, "together", &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::Column(body) | StmtKind::Row(body) => {
                self.line(level, if matches!(s.kind, StmtKind::Column(_)) { "column" } else { "row" }, &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::Label(words) => self.with(level, "label ", words, "", &s.trail),
            StmtKind::Button { label, does } => {
                self.with(level, "button ", label, " does", &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Every { seconds, does } => {
                self.with(level, "every ", seconds, " seconds does", &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Pick { items, into } => self.with(level, "pick ", items, &format!(" into {}", flow(into, 9, level, false)), &s.trail),
            StmtKind::Typed { key, does } => {
                self.line(level, &format!("typed {} does", key), &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Closing { does } => {
                self.line(level, "closing does", &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Opened { place, does } => {
                self.line(level, &format!("opened {} does", place), &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Canvas { wide, tall, fills, draws, pressed, dragged, released, scrolled } => {
                let size = if *fills { String::from("canvas fills") } else { format!("canvas {} by {}", wide.1, tall.1) };
                self.line(level, &size, &s.trail);
                self.block(draws, level + 1);
                for (word, p) in [("pressed", pressed), ("dragged", dragged), ("released", released), ("scrolled", scrolled)] {
                    if let Some(p) = p {
                        let steps = p.steps.as_ref().map_or(String::new(), |s| format!(", {}", s));
                        self.line(level, &format!("{} {}, {}{} does", word, p.x, p.y, steps), &p.trail);
                        self.block(&p.does, level + 1);
                    }
                }
                end(self);
            }
            StmtKind::Dialog { title, body } | StmtKind::Menu { title, body } => {
                self.with(level, if matches!(s.kind, StmtKind::Dialog { .. }) { "dialog " } else { "menu " }, title, "", &s.trail);
                self.block(body, level + 1);
                end(self);
            }
            StmtKind::Item { label, does } => {
                self.with(level, "item ", label, " does", &s.trail);
                self.block(does, level + 1);
                end(self);
            }
            StmtKind::Field { label, into, lines } => {
                let lines = lines.as_ref().map(|l| format!(" lines {}", l.1)).unwrap_or_default();
                self.with(level, "field ", label, &format!(" into {}{}", flow(into, 9, level, false), lines), &s.trail)
            }
            StmtKind::Slider { label, low, high, into } => {
                let rest = format!(" from {} to {} into {}", flow(low, 0, level, false), flow(high, 0, level, false), flow(into, 9, level, false));
                self.with(level, "slider ", label, &rest, &s.trail)
            }
            StmtKind::Tick { label, into } => self.with(level, "tick ", label, &format!(" into {}", flow(into, 9, level, false)), &s.trail),
            StmtKind::Space => self.line(level, "space", &s.trail),
        }
    }
}
