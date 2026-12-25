//! Layout of generated Rust expressions as rustfmt lays them out (default
//! configuration, edition 2024), so generated code is rustfmt-clean without
//! running rustfmt: generation stays deterministic and free of tools.
//!
//! This is a port of the parts of rustfmt's algorithm the generators need:
//! shapes (the column an expression starts at, the indentation of its block
//! and the width left), binary operators (`pairs.rs`), method chains
//! (`chains.rs`), call arguments (`overflow.rs`, `lists.rs`), `if`
//! expressions, closures, and the right-hand side of `let` and assignments
//! (`choose_rhs`). Each construct first tries one line, then the layout
//! rustfmt would choose; the widths are rustfmt's defaults.

/// rustfmt's `max_width`.
pub const MAX: usize = 100;
const TAB: usize = 4;
/// `fn_call_width`: the arguments of a call on one line.
const CALL: usize = 60;
/// `chain_width`: a method chain on one line.
const CHAIN: usize = 60;
/// `single_line_if_else_max_width`.
const IF_ELSE: usize = 50;

/// An expression to lay out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doc {
    /// Text that is never broken (a name, a literal, a path).
    Atom(String),
    /// `open inner close`: `!x`, `(x)`, `(x as i64)`.
    Wrap(String, Box<Doc>, String),
    /// `lhs op rhs`.
    Binary(&'static str, Box<Doc>, Box<Doc>),
    /// `callee(args)`.
    Call(String, Vec<Doc>),
    /// `root.link.link(…)`.
    Chain(Box<Doc>, Vec<Link>),
    /// `|params| body`.
    Closure(String, Box<Doc>),
    /// `if cond { then } else { other }` (`else if` when `other` is an `If`).
    If(Box<Doc>, Box<Doc>, Option<Box<Doc>>),
    /// A value computed in rounds: a block with a bounded loop.
    Repeat {
        var: String,
        start: Box<Doc>,
        rounds: String,
        stop: Box<Doc>,
        step: Box<Doc>,
    },
}

/// One link of a method chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// `.name`
    Field(String),
    /// `.name(args)`; the name may carry a turbofish (`sum::<i64>`).
    Method(String, Vec<Doc>),
}

impl Doc {
    pub fn atom(text: impl Into<String>) -> Doc {
        Doc::Atom(text.into())
    }

    /// `callee(args)`.
    pub fn call(callee: impl Into<String>, args: Vec<Doc>) -> Doc {
        Doc::Call(callee.into(), args)
    }

    /// `self.method(args)`: extends a chain, or starts one. A dotted path
    /// (`self.readings`) is a chain of fields, as rustfmt reads it.
    pub fn method(self, name: impl Into<String>, args: Vec<Doc>) -> Doc {
        self.link(Link::Method(name.into(), args))
    }

    fn link(self, link: Link) -> Doc {
        match self {
            Doc::Chain(root, mut links) => {
                links.push(link);
                Doc::Chain(root, links)
            }
            Doc::Atom(text) if is_path(&text) => {
                let mut parts = text.split('.');
                let root = Doc::atom(parts.next().unwrap_or_default());
                let mut links: Vec<Link> = parts.map(|p| Link::Field(p.to_string())).collect();
                links.push(link);
                Doc::Chain(Box::new(root), links)
            }
            other => Doc::Chain(Box::new(other), vec![link]),
        }
    }

    pub fn wrap(open: impl Into<String>, inner: Doc, close: impl Into<String>) -> Doc {
        Doc::Wrap(open.into(), Box::new(inner), close.into())
    }

    pub fn binary(op: &'static str, lhs: Doc, rhs: Doc) -> Doc {
        Doc::Binary(op, Box::new(lhs), Box::new(rhs))
    }

    pub fn closure(params: impl Into<String>, body: Doc) -> Doc {
        Doc::Closure(params.into(), Box::new(body))
    }

    pub fn if_else(cond: Doc, then: Doc, other: Option<Doc>) -> Doc {
        Doc::If(Box::new(cond), Box::new(then), other.map(Box::new))
    }

    /// The expression on one line.
    pub fn flat(&self) -> String {
        match self {
            Doc::Atom(s) => s.clone(),
            Doc::Wrap(o, d, c) => format!("{o}{}{c}", d.flat()),
            Doc::Binary(op, l, r) => format!("{} {op} {}", l.flat(), r.flat()),
            Doc::Call(f, args) => format!("{f}({})", flat_list(args)),
            Doc::Chain(root, links) => {
                let mut s = root.flat();
                for l in links {
                    s.push_str(&link_flat(l));
                }
                s
            }
            Doc::Closure(p, body) => format!("{p} {}", body.flat()),
            Doc::If(c, t, o) => match o {
                None => format!("if {} {{ {} }}", c.flat(), t.flat()),
                Some(o) if matches!(**o, Doc::If(..)) => {
                    format!("if {} {{ {} }} else {}", c.flat(), t.flat(), o.flat())
                }
                Some(o) => format!("if {} {{ {} }} else {{ {} }}", c.flat(), t.flat(), o.flat()),
            },
            Doc::Repeat {
                var,
                start,
                rounds,
                stop,
                step,
            } => format!(
                "{{ let mut {var} = {}; for _ in 0..{rounds} {{ if {} {{ break; }} let next = {}; {var} = next; }} {var} }}",
                start.flat(),
                stop.flat(),
                step.flat()
            ),
        }
    }
}

/// Whether the expression starts with a block (`{ … } <= x`): at the start
/// of a line, Rust would read the block as a statement, so it needs
/// parentheses there.
pub fn starts_with_block(d: &Doc) -> bool {
    match d {
        Doc::Repeat { .. } => true,
        Doc::Binary(_, l, _) => starts_with_block(l),
        Doc::Chain(root, _) => starts_with_block(root),
        _ => false,
    }
}

fn is_path(text: &str) -> bool {
    text.contains('.')
        && text
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

fn flat_list(args: &[Doc]) -> String {
    args.iter().map(Doc::flat).collect::<Vec<_>>().join(", ")
}

fn link_flat(l: &Link) -> String {
    match l {
        Link::Field(f) => format!(".{f}"),
        Link::Method(m, args) => format!(".{m}({})", flat_list(args)),
    }
}

/// Where an expression goes: rustfmt's `Shape` (block indentation only).
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// The indentation of the block the expression is in.
    indent: usize,
    /// Columns from `indent` to where the expression starts.
    offset: usize,
    /// Columns left for the first line.
    width: usize,
}

impl Shape {
    fn indented(indent: usize) -> Shape {
        Shape {
            indent,
            offset: 0,
            width: MAX.saturating_sub(indent),
        }
    }

    fn offset_left(self, n: usize) -> Option<Shape> {
        Some(Shape {
            offset: self.offset + n,
            width: self.width.checked_sub(n)?,
            ..self
        })
    }

    fn sub_width(self, n: usize) -> Option<Shape> {
        Some(Shape {
            width: self.width.checked_sub(n)?,
            ..self
        })
    }

    fn used(self) -> usize {
        self.indent + self.offset
    }

    /// What follows the expression on its last line (`;`, `)`).
    fn rhs_overhead(self) -> usize {
        MAX.saturating_sub(self.used() + self.width)
    }

    /// The next block level, as wide as the line allows, less what follows.
    fn nested(self) -> Option<Shape> {
        Shape::indented(self.indent + TAB).sub_width(self.rhs_overhead())
    }
}

fn pad(n: usize) -> String {
    " ".repeat(n)
}

fn first_width(s: &str) -> usize {
    s.lines().next().map_or(0, str::len)
}

fn last_width(s: &str) -> usize {
    s.rsplit('\n').next().map_or(0, str::len)
}

fn newlines(s: &str) -> usize {
    s.matches('\n').count()
}

/// Lay out `d` in `sh`; `None` when rustfmt could not either.
fn fmt(d: &Doc, sh: Shape) -> Option<String> {
    match d {
        Doc::Atom(s) => (s.len() <= sh.width).then(|| s.clone()),
        Doc::Wrap(o, inner, c) => {
            let s = fmt(inner, sh.offset_left(o.len())?.sub_width(c.len())?)?;
            Some(format!("{o}{s}{c}"))
        }
        Doc::Binary(..) => binary(d, sh),
        Doc::Call(f, args) => {
            let inside = args_list(args, sh.offset_left(f.len())?)?;
            Some(format!("{f}{inside}"))
        }
        Doc::Chain(root, links) => chain(root, links, sh),
        Doc::Closure(p, body) => {
            let one = sh
                .offset_left(p.len() + 1)
                .and_then(|s| fmt(body, s))
                .filter(|b| !b.contains('\n'));
            match one {
                Some(b) => Some(format!("{p} {b}")),
                None => {
                    let inner = sh.nested()?;
                    let b = fmt(body, Shape::indented(inner.indent))?;
                    Some(format!(
                        "{p} {{\n{}{b}\n{}}}",
                        pad(inner.indent),
                        pad(sh.indent)
                    ))
                }
            }
        }
        Doc::If(..) => if_else(d, sh),
        Doc::Repeat {
            var,
            start,
            rounds,
            stop,
            step,
        } => {
            let i = sh.indent;
            let inner = Shape::indented(i + TAB);
            let body = Shape::indented(i + 2 * TAB);
            let mut s = "{\n".to_string();
            s.push_str(&statement_in(
                inner,
                &format!("let mut {var} ="),
                start,
                ";",
            ));
            s.push_str(&format!("{}for _ in 0..{rounds} {{\n", pad(i + TAB)));
            let cond = fmt(stop, body.offset_left(3)?.sub_width(2)?)?;
            s.push_str(&format!(
                "{}if {cond} {{\n{}break;\n{}}}\n",
                pad(i + 2 * TAB),
                pad(i + 3 * TAB),
                pad(i + 2 * TAB)
            ));
            s.push_str(&statement_in(body, "let next =", step, ";"));
            s.push_str(&format!("{}{var} = next;\n", pad(i + 2 * TAB)));
            s.push_str(&format!(
                "{}}}\n{}{var}\n{}}}",
                pad(i + TAB),
                pad(i + TAB),
                pad(i)
            ));
            Some(s)
        }
    }
}

/// Binary operators, as rustfmt's `rewrite_all_pairs`: operands of the same
/// operator are a list, on one line or one per line.
fn binary(d: &Doc, sh: Shape) -> Option<String> {
    let Doc::Binary(top, ..) = d else {
        return None;
    };
    // The operands of the left spine with the same operator, in order.
    let mut list: Vec<&Doc> = Vec::new();
    let mut seps: Vec<&str> = Vec::new();
    let mut node = d;
    let mut rights = Vec::new();
    while let Doc::Binary(op, l, r) = node {
        if op != top {
            break;
        }
        rights.push((*op, &**r));
        node = l;
    }
    list.push(node);
    for (op, r) in rights.into_iter().rev() {
        seps.push(op);
        list.push(r);
    }
    let nested = sh.nested()?;
    let rewrites: Vec<Option<String>> = list
        .iter()
        .enumerate()
        .map(|(i, e)| {
            if i == 0 {
                fmt(e, sh)
            } else {
                fmt(e, nested.offset_left(seps[i - 1].len() + 1)?)
            }
        })
        .collect();
    one_line_pairs(&list, &rewrites, &seps, sh).or_else(|| {
        // One operand per line, the operator first.
        let mut result = rewrites[0].clone()?;
        for i in 1..list.len() {
            let s = seps[i - 1];
            let offset = if result.contains('\n') { 0 } else { sh.used() };
            if last_width(&result) + offset <= nested.used() {
                // Snuggled onto the previous line, to avoid an orphan.
                let trimmed = last_width(&result) - leading_spaces(&result);
                if let Some(rw) = sh
                    .offset_left(s.len() + 2 + trimmed)
                    .and_then(|line| fmt(list[i], line))
                {
                    result.push_str(&format!(" {s} {rw}"));
                    continue;
                }
            }
            result.push_str(&format!(
                "\n{}{s} {}",
                pad(nested.indent),
                rewrites[i].clone()?
            ));
        }
        Some(result)
    })
}

fn leading_spaces(s: &str) -> usize {
    let last = s.rsplit('\n').next().unwrap_or("");
    last.len() - last.trim_start().len()
}

fn one_line_pairs(
    list: &[&Doc],
    rewrites: &[Option<String>],
    seps: &[&str],
    sh: Shape,
) -> Option<String> {
    let mut result = String::new();
    for (rw, s) in rewrites.iter().zip(seps) {
        let rw = rw.as_ref()?;
        if rw.contains('\n') || result.len() > sh.width {
            return None;
        }
        result.push_str(&format!("{rw} {s} "));
    }
    let prefix = result.len();
    let last = fmt(list[list.len() - 1], sh.offset_left(last_width(&result))?)?;
    result.push_str(&last);
    if first_width(&result) > sh.width {
        return None;
    }
    if !(!result.contains('\n') || last.starts_with('{')) && (last.starts_with('(') || prefix > TAB)
    {
        return None;
    }
    fits(&result, sh).then_some(result)
}

/// The first line fits the shape and no line passes the right margin.
fn fits(s: &str, sh: Shape) -> bool {
    first_width(s) <= sh.width && s.lines().skip(1).all(|l| l.len() <= MAX)
}

/// The parenthesised arguments of a call that starts `sh` (after the
/// callee), as rustfmt's `overflow.rs`: on one line, with the last argument
/// overflowing, or one per line.
fn args_list(args: &[Doc], sh: Shape) -> Option<String> {
    if args.is_empty() {
        return (sh.width >= 2).then(|| "()".to_string());
    }
    let nested = sh.nested()?.sub_width(1)?;
    let one_line_width = sh.width.checked_sub(2)?.min(CALL);
    let items: Vec<Option<String>> = args.iter().map(|a| fmt(a, nested)).collect();
    let single = |i: &Option<String>| i.as_ref().is_some_and(|s| !s.contains('\n'));
    let total = |items: &[Option<String>]| {
        items
            .iter()
            .map(|i| i.as_ref().map_or(0, |s| first_width(s)))
            .sum::<usize>()
            + 2 * (items.len() - 1)
    };
    // The last argument overflowing: a closure, or a lone call.
    let last = &args[args.len() - 1];
    if overflows(last, args.len()) && items[..items.len() - 1].iter().all(single) {
        let before: usize = if args.len() > 1 {
            total(&items[..items.len() - 1]) + 2
        } else {
            0
        };
        let rw = sh
            .offset_left(1 + before)
            .and_then(|s| s.sub_width(1))
            .and_then(|s| fmt(last, s));
        if let Some(rw) = rw {
            let mut chosen = rw.clone();
            if args.len() == 1 && newlines(&rw) == 1 {
                // A lone argument broken once: placed whole when it fits.
                if let Some(n) = &items[0]
                    && !n.contains('\n')
                {
                    chosen = n.clone();
                }
            }
            let mut all: Vec<Option<String>> = items[..items.len() - 1].to_vec();
            all.push(Some(chosen.clone()));
            if total(&all) <= one_line_width
                && (!chosen.contains('\n') || args.len() > 1 || chosen == rw)
            {
                let inside = all.iter().map(|i| i.clone().unwrap_or_default());
                let inside = inside.collect::<Vec<_>>().join(", ");
                if !inside.contains('\n') || chosen == rw {
                    return Some(format!("({inside})"));
                }
            }
        }
    }
    if items.iter().all(single) && total(&items) <= one_line_width {
        let inside = items.iter().map(|i| i.clone().unwrap_or_default());
        return Some(format!("({})", inside.collect::<Vec<_>>().join(", ")));
    }
    let mut s = "(\n".to_string();
    for i in &items {
        s.push_str(&format!("{}{},\n", pad(nested.indent), i.clone()?));
    }
    s.push_str(&format!("{})", pad(sh.indent)));
    Some(s)
}

fn overflows(d: &Doc, count: usize) -> bool {
    match d {
        Doc::Closure(..) | Doc::Repeat { .. } => true,
        Doc::Call(..) => count == 1,
        Doc::Chain(_, links) => count == 1 && matches!(links.last(), Some(Link::Method(..))),
        Doc::Wrap(o, inner, _) if o == "!" || o == "-" => overflows(inner, count),
        _ => false,
    }
}

/// A method chain, as rustfmt's `chains.rs` (block indentation): on one line
/// up to `chain_width`, otherwise one link per line.
fn chain(root: &Doc, links: &[Link], sh: Shape) -> Option<String> {
    let mut root_rw = fmt(root, sh)?;
    let mut links = links;
    // A short root takes the next links (`self.readings`) when the chain
    // starts at the beginning of a line.
    let tab = TAB.saturating_sub(sh.offset);
    while root_rw.len() <= tab && !root_rw.contains('\n') && !links.is_empty() {
        let s = sh.offset_left(root_rw.len())?;
        root_rw.push_str(&link_fmt(&links[0], s)?);
        links = &links[1..];
    }
    if links.is_empty() {
        return Some(root_rw);
    }
    // Every link on the line of the root, within `chain_width` when there
    // is more than one.
    let budget = if links.len() == 1 {
        sh.width
    } else {
        sh.width.min(CHAIN)
    };
    let mut one = root_rw.clone();
    for l in links {
        match sh.offset_left(one.len()).and_then(|s| link_fmt(l, s)) {
            Some(rw) if !rw.contains('\n') && !one.contains('\n') => one.push_str(&rw),
            _ => {
                one.clear();
                break;
            }
        }
    }
    if !one.is_empty() && one.len() <= budget {
        return Some(one);
    }
    let child = sh.nested()?;
    let mut s = root_rw;
    for l in links {
        let rw = link_fmt(l, child)?;
        s.push_str(&format!("\n{}{rw}", pad(child.indent)));
    }
    Some(s)
}

fn link_fmt(l: &Link, sh: Shape) -> Option<String> {
    match l {
        Link::Field(f) => (f.len() < sh.width).then(|| format!(".{f}")),
        Link::Method(m, args) => {
            let inside = args_list(args, sh.offset_left(m.len() + 1)?)?;
            Some(format!(".{m}{inside}"))
        }
    }
}

/// `if c { a } else { b }`: on one line when short and simple, otherwise
/// with the blocks on their own lines.
fn if_else(d: &Doc, sh: Shape) -> Option<String> {
    let Doc::If(c, t, o) = d else { return None };
    if let Some(o) = o.as_deref().filter(|o| !matches!(o, Doc::If(..))) {
        let one = d.flat();
        if one.len() <= IF_ELSE.min(sh.width)
            && simple(t)
            && simple(o)
            && simple(c)
            && fmt(c, Shape::indented(sh.indent)).is_some()
        {
            return Some(one);
        }
    }
    let inner = Shape::indented(sh.indent + TAB);
    let cond = fmt(c, sh.offset_left(3)?.sub_width(2)?)?;
    let mut s = format!("if {cond} {{\n");
    s.push_str(&format!("{}{}\n", pad(inner.indent), fmt(t, inner)?));
    match o.as_deref() {
        None => s.push_str(&format!("{}}}", pad(sh.indent))),
        Some(o @ Doc::If(..)) => {
            let rest = if_else(o, Shape::indented(sh.indent).offset_left(7)?)?;
            s.push_str(&format!("{}}} else {rest}", pad(sh.indent)));
        }
        Some(o) => s.push_str(&format!(
            "{}}} else {{\n{}{}\n{}}}",
            pad(sh.indent),
            pad(inner.indent),
            fmt(o, inner)?,
            pad(sh.indent)
        )),
    }
    Some(s)
}

/// Expressions rustfmt keeps in a one-line `if … else …`.
fn simple(d: &Doc) -> bool {
    !matches!(d, Doc::If(..) | Doc::Repeat { .. } | Doc::Closure(..)) && !d.flat().contains('\n')
}

/// A statement `head = value tail` (`let x =`, `self.a +=`, or empty for an
/// expression statement) at `indent`, ending with a newline, as rustfmt's
/// `rewrite_assign_rhs` and `choose_rhs`: the value on the line of the head
/// when it fits there, otherwise on the next line when that is better.
pub fn statement(indent: usize, head: &str, value: &Doc, tail: &str) -> String {
    statement_in(Shape::indented(indent), head, value, tail)
}

fn statement_in(sh: Shape, head: &str, value: &Doc, tail: &str) -> String {
    let i = pad(sh.indent);
    let flat = || {
        format!(
            "{i}{head}{}{}{tail}\n",
            if head.is_empty() { "" } else { " " },
            value.flat()
        )
    };
    let Some(sh) = sh.sub_width(tail.len()) else {
        return flat();
    };
    if head.is_empty() {
        return match fmt(value, sh) {
            Some(v) => format!("{i}{v}{tail}\n"),
            None => flat(),
        };
    }
    let Some(orig_shape) = sh.offset_left(head.len() + 1) else {
        return flat();
    };
    let orig = fmt(value, orig_shape);
    if let Some(o) = &orig
        && !o.contains('\n')
    {
        return format!("{i}{head} {o}{tail}\n");
    }
    let next_shape = orig_shape.nested();
    let next = next_shape.and_then(|s| fmt(value, s));
    let next_pad = pad(sh.indent + TAB);
    match (orig, next) {
        (Some(o), Some(n)) if !next_shape.is_some_and(|s| fits(&n, s)) => {
            format!("{i}{head} {o}{tail}\n")
        }
        (Some(o), Some(n)) if prefer_next_line(&o, &n) => {
            format!("{i}{head}\n{next_pad}{n}{tail}\n")
        }
        (None, Some(n)) => format!("{i}{head}\n{next_pad}{n}{tail}\n"),
        (Some(o), _) => format!("{i}{head} {o}{tail}\n"),
        (None, None) => flat(),
    }
}

fn prefer_next_line(orig: &str, next: &str) -> bool {
    let ends = |s: &str, c: char| s.lines().next().is_some_and(|l| l.ends_with(c));
    !next.contains('\n')
        || newlines(orig) > newlines(next) + 1
        || ends(orig, '(') && !ends(next, '(')
        || ends(orig, '{') && !ends(next, '{')
        || ends(orig, '[') && !ends(next, '[')
}

/// The head of an `if` statement at `indent`, through its `{` and newline:
/// `if cond {` when the condition fits on the line, otherwise the condition
/// broken as rustfmt breaks it and the `{` on a line of its own.
pub fn if_head(indent: usize, cond: &Doc) -> String {
    let i = pad(indent);
    let sh = Shape::indented(indent)
        .offset_left(3)
        .and_then(|s| s.sub_width(2));
    match sh.and_then(|sh| fmt(cond, sh)) {
        Some(c) if !c.contains('\n') => format!("{i}if {c} {{\n"),
        Some(c) => format!("{i}if {c}\n{i}{{\n"),
        None => format!("{i}if {} {{\n", cond.flat()),
    }
}

/// An expression laid out at the start of a line at `indent` (a function's
/// result, a block's value), without a trailing newline.
pub fn expression(indent: usize, value: &Doc) -> String {
    fmt(value, Shape::indented(indent)).unwrap_or_else(|| value.flat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain_of(root: &str, calls: &[(&str, Vec<Doc>)]) -> Doc {
        let mut d = Doc::atom(root);
        for (m, a) in calls {
            d = d.method(*m, a.clone());
        }
        d
    }

    #[test]
    fn a_long_chain_goes_one_link_per_line() {
        let d = chain_of(
            "self.readings",
            &[
                ("first", vec![]),
                ("cloned", vec![]),
                ("expect", vec![Doc::atom("\"not empty: rule R.ListEnd\"")]),
            ],
        );
        assert_eq!(
            statement(16, "self.first_seen =", &d, ";"),
            "                self.first_seen = self\n                    .readings\n                    .first()\n                    .cloned()\n                    .expect(\"not empty: rule R.ListEnd\");\n"
        );
    }

    #[test]
    fn a_short_if_else_stays_on_one_line() {
        let d = Doc::if_else(
            Doc::binary("<", Doc::atom("n"), Doc::atom("7")),
            Doc::atom("n"),
            Some(Doc::call(
                "remainder",
                vec![Doc::binary("-", Doc::atom("n"), Doc::atom("7"))],
            )),
        );
        assert_eq!(
            expression(4, &d),
            "if n < 7 { n } else { remainder(n - 7) }"
        );
    }
}
