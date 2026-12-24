//! Printing from a grammar (step 54b): an object of a metamodel, as its
//! canonical IR JSON, written by walking a printing grammar, the same for
//! every target. The grammar's assignments say which attribute each part
//! prints; nothing else is decided here.
//!
//! - A choice prints its first alternative that fits: its `#Kind` is the
//!   object's kind (or enumeration value), each value it assigns is
//!   present, each list it takes an item from has one left, each flag it
//!   reads is true.
//! - An optional part prints when it fits and assigns something; a
//!   repetition prints while it fits and takes items.
//! - `name=RULE` prints the attribute's value with that rule; a rule named
//!   without assignment prints the same object.
//! - A class of words prints the value: `STRING` in double quotes,
//!   `DOCUMENTATION` as a documentation comment, any other as it is.
//!
//! The text is laid out plainly ([`layout`]): a line per statement and
//! member, blocks indented by braces. Targets with a formatter take it from
//! there (step 54a); others keep this layout.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::grammars::{AssignOperator, LayoutKind, PrintingGrammar, Term};

/// A token of the output, and whether it is a word of the grammar (a
/// keyword or punctuation) rather than a value; or a layout mark of the
/// grammar (`? newline ?`), with no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub keyword: bool,
    pub mark: Option<LayoutKind>,
    /// The width of a group (`? group 60 ?`).
    pub width: Option<usize>,
    /// The layouts of an alternative that must fit (`? fits ?`), in
    /// order: the first that fits is written, else the last.
    pub choices: Vec<Vec<Token>>,
}

/// The text of `value` printed by the rule `rule` of `g`: laid out by the
/// grammar's marks when it has any (step 54d), else by [`layout`].
pub fn print(g: &PrintingGrammar, rule: &str, value: &Value) -> Result<String, String> {
    let tokens = tokens(g, rule, value)?;
    Ok(if g.rules.iter().any(|r| has_marks(&r.body)) {
        marked(
            &tokens,
            g.indentation.unwrap_or(2) as usize,
            g.width.unwrap_or(100) as usize,
        )
    } else {
        layout(&tokens)
    })
}

fn has_marks(t: &Term) -> bool {
    match t {
        Term::Layout { .. } => true,
        Term::Sequence { items } => items.iter().any(has_marks),
        Term::Alternatives { options } => options.iter().any(has_marks),
        Term::Optional { term } | Term::Repetition { term } | Term::Assignment { term, .. } => {
            has_marks(term)
        }
        Term::Literal { .. } | Term::Lexeme { .. } | Term::RuleRef { .. } | Term::Case { .. } => {
            false
        }
    }
}

/// Tokens joined by the grammar's layout marks alone: one space between
/// words on a line unless `? glue ?` is between them; `? newline ?` ends
/// the line (two make an empty one); `? indent ?` and `? dedent ?` move the
/// indentation of the lines after by `step` spaces (the grammar's
/// `? indentation N ?`, two by default); `? flush ?` starts the next line
/// at the left margin. A group (`? group N ?` … `? end ?`) is written on
/// one line when it fits its width `N` and what follows it on its line
/// fits `max` (`? width N ?`, 100 by default), else broken at its
/// `? line ?` marks; of the layouts of an alternative that must fit
/// (`? fits ?`), the first whose lines fit is written, else the last. No
/// line ends in a space.
pub fn marked(tokens: &[Token], step: usize, max: usize) -> String {
    let mut st = Layout {
        out: String::new(),
        indent: 0,
        line_start: true,
        glue: false,
        flush: false,
        broken: false,
    };
    st.render(tokens, false, step, max);
    st.out
}

/// The state of [`marked`] as it writes.
struct Layout {
    out: String,
    indent: usize,
    line_start: bool,
    glue: bool,
    flush: bool,
    /// Whether a group was broken: an alternative that must fit then does
    /// not.
    broken: bool,
}

impl Layout {
    /// A copy to try something on: only the current line of the output is
    /// copied, with the offset it starts at in this one.
    fn trial(&self) -> (Layout, usize) {
        let cut = self.out.rfind('\n').map_or(0, |i| i + 1);
        let one = Layout {
            out: self.out[cut..].to_string(),
            indent: self.indent,
            line_start: self.line_start,
            glue: self.glue,
            flush: self.flush,
            broken: self.broken,
        };
        (one, cut)
    }

    /// Takes what was tried on a copy made at `cut`.
    fn adopt(&mut self, one: Layout, cut: usize) {
        self.out.truncate(cut);
        self.out += &one.out;
        self.indent = one.indent;
        self.line_start = one.line_start;
        self.glue = one.glue;
        self.flush = one.flush;
        self.broken = one.broken;
    }

    /// The column the next character is written at.
    fn column(&self) -> usize {
        let line = self.out.rsplit('\n').next().unwrap_or_default();
        line.chars().count()
    }

    /// Whether every line written since `from` (a byte offset) fits `max`.
    fn fits_since(&self, from: usize, max: usize) -> bool {
        let start = self.out[..from].rfind('\n').map_or(0, |i| i + 1);
        self.out[start..]
            .split('\n')
            .all(|l| l.chars().count() <= max)
    }

    fn word(&mut self, text: &str, step: usize) {
        let margin = " ".repeat(self.indent * step);
        if self.line_start && self.flush {
            self.flush = false;
        } else if self.line_start {
            self.out += &margin;
        } else if !self.glue {
            self.out.push(' ');
        }
        // The lines of a word after its first take the margin, empty lines
        // none.
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.out.push('\n');
                if !line.is_empty() {
                    self.out += &margin;
                }
            }
            self.out += line;
        }
        self.line_start = false;
        self.glue = false;
    }

    fn newline(&mut self) {
        self.out.push('\n');
        self.line_start = true;
    }

    /// Writes `tokens`; in a group written on one line, `flat`.
    fn render(&mut self, tokens: &[Token], flat: bool, step: usize, max: usize) {
        let mut i = 0;
        while i < tokens.len() {
            let t = &tokens[i];
            if !t.choices.is_empty() {
                self.choose(&t.choices, &tokens[i + 1..], flat, step, max);
                i += 1;
                continue;
            }
            match &t.mark {
                Some(LayoutKind::Newline) => self.newline(),
                Some(LayoutKind::Indent) => self.indent += 1,
                Some(LayoutKind::Dedent) => self.indent = self.indent.saturating_sub(1),
                Some(LayoutKind::Glue) => self.glue = true,
                Some(LayoutKind::Flush) => self.flush = true,
                Some(LayoutKind::Line) => {
                    if !flat {
                        self.newline();
                    }
                }
                Some(LayoutKind::Fits | LayoutKind::End) => {}
                Some(LayoutKind::Group) => {
                    let end = group_end(tokens, i);
                    let inner = &tokens[i + 1..end];
                    let (mut one, cut) = self.trial();
                    let before = one.column();
                    one.render(inner, true, step, max);
                    let width = one.column().saturating_sub(before);
                    let fits = !one.out.contains('\n')
                        && t.width.is_none_or(|w| width <= w)
                        && one.column() + rest(&tokens[end + 1..], one.glue) <= max;
                    if flat || fits {
                        self.adopt(one, cut);
                    } else {
                        self.render(inner, false, step, max);
                        self.broken = true;
                    }
                    i = end;
                }
                None => self.word(&t.text, step),
            }
            i += 1;
        }
    }

    /// Writes the first of `choices` whose lines fit `max`, with what
    /// follows it on its line, and whose groups are all on one line; else
    /// the last.
    fn choose(
        &mut self,
        choices: &[Vec<Token>],
        after: &[Token],
        flat: bool,
        step: usize,
        max: usize,
    ) {
        let broken = self.broken;
        for (k, c) in choices.iter().enumerate() {
            let (mut one, cut) = self.trial();
            let from = one.out.len();
            one.broken = false;
            one.render(c, flat, step, max);
            let last = k + 1 == choices.len();
            if last
                || (!one.broken
                    && one.fits_since(from, max)
                    && one.column() + rest(after, one.glue) <= max)
            {
                one.broken |= broken;
                self.adopt(one, cut);
                return;
            }
        }
    }
}

/// Whether an alternative is taken only when its layout fits: it starts
/// with `? fits ?`.
fn must_fit(t: &Term) -> bool {
    match t {
        Term::Layout {
            kind: LayoutKind::Fits,
            ..
        } => true,
        Term::Sequence { items } => items.first().is_some_and(must_fit),
        _ => false,
    }
}

/// The index of the `? end ?` of the group that starts at `at`.
fn group_end(tokens: &[Token], at: usize) -> usize {
    let mut depth = 0;
    for (i, t) in tokens.iter().enumerate().skip(at) {
        match t.mark {
            Some(LayoutKind::Group) => depth += 1,
            Some(LayoutKind::End) => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    tokens.len().saturating_sub(1)
}

/// The width of what follows on its line, up to the first place it may
/// end: a new line or a `? line ?`; groups and choices measured on one
/// line (their first layout).
fn rest(tokens: &[Token], glued: bool) -> usize {
    let mut width = 0;
    let mut glue = glued;
    for t in tokens {
        if let Some(c) = t.choices.first() {
            width += rest(c, glue);
            continue;
        }
        match t.mark {
            Some(LayoutKind::Newline | LayoutKind::Line) => break,
            Some(LayoutKind::Glue) => glue = true,
            Some(_) => {}
            None => {
                if !glue {
                    width += 1;
                }
                width += t
                    .text
                    .split('\n')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .count();
                if t.text.contains('\n') {
                    break;
                }
                glue = false;
            }
        }
    }
    width
}

/// The tokens of `value` printed by the rule `rule` of `g`.
pub fn tokens(g: &PrintingGrammar, rule: &str, value: &Value) -> Result<Vec<Token>, String> {
    let p = Printer::new(g)?;
    let body = p.rules.get(rule).ok_or(format!("no rule {rule}"))?;
    let mut out = Vec::new();
    let mut cursors = BTreeMap::new();
    if p.emit(body, value, &mut cursors, &mut out, 0) {
        Ok(out)
    } else {
        Err(format!(
            "the rule {rule} cannot print this {}",
            describe(value)
        ))
    }
}

fn describe(v: &Value) -> String {
    kind_of(v).unwrap_or("value").to_string()
}

/// The kind of a union value (`{"LocalName": {…}}`, or `"BreakStatement"`
/// for a kind without fields) or the value of an enumeration (`"Plus"`).
fn kind_of(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) if s.starts_with(|c: char| c.is_ascii_uppercase()) => Some(s),
        Value::Object(m) if m.len() == 1 => {
            let (k, inner) = m.iter().next()?;
            (k.starts_with(|c: char| c.is_ascii_uppercase()) && inner.is_object()).then_some(k)
        }
        _ => None,
    }
}

/// The fields of an object, inside its kind for a union value.
fn fields(v: &Value) -> Option<&serde_json::Map<String, Value>> {
    match v {
        Value::Object(m) if kind_of(v).is_some() => m.values().next()?.as_object(),
        Value::Object(m) => Some(m),
        _ => None,
    }
}

struct Printer<'a> {
    rules: BTreeMap<&'a str, &'a Term>,
    /// Rules whose printing reads the object (an assignment or a case,
    /// directly or through rules named without assignment).
    reads: BTreeSet<&'a str>,
    /// What [`Self::leading`] found for each term already asked about, by
    /// the term's address in the grammar.
    leading: std::cell::RefCell<BTreeMap<usize, Option<std::rc::Rc<BTreeSet<String>>>>>,
}

/// Deep enough for any model; a grammar that recurses without reading
/// anything is refused instead of looping.
const DEPTH: usize = 400;

impl<'a> Printer<'a> {
    fn new(g: &'a PrintingGrammar) -> Result<Self, String> {
        let rules: BTreeMap<&str, &Term> =
            g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect();
        let mut reads = BTreeSet::new();
        loop {
            let before = reads.len();
            for (name, body) in &rules {
                if reads_object(body, &reads) {
                    reads.insert(*name);
                }
            }
            if reads.len() == before {
                break;
            }
        }
        Ok(Printer {
            rules,
            reads,
            leading: std::cell::RefCell::default(),
        })
    }

    /// Prints `t` for the object `v`, appending to `out`; false (with `out`
    /// and `cursors` as they were) when it does not fit.
    fn emit(
        &self,
        t: &Term,
        v: &Value,
        cursors: &mut BTreeMap<String, usize>,
        out: &mut Vec<Token>,
        depth: usize,
    ) -> bool {
        if depth > DEPTH {
            return false;
        }
        let saved = (cursors.clone(), out.len());
        let ok = self.emit_inner(t, v, cursors, out, depth);
        if !ok {
            *cursors = saved.0;
            out.truncate(saved.1);
        }
        ok
    }

    fn emit_inner(
        &self,
        t: &Term,
        v: &Value,
        cursors: &mut BTreeMap<String, usize>,
        out: &mut Vec<Token>,
        depth: usize,
    ) -> bool {
        match t {
            Term::Literal { text } => {
                out.push(Token {
                    text: text.clone(),
                    keyword: true,
                    mark: None,
                    width: None,
                    choices: Vec::new(),
                });
                true
            }
            // A word class that only tests its value: the factor of a
            // number written with its unit is 1 (step 56a).
            Term::Lexeme { class } if class == "TUML_ONE" => v.as_i64() == Some(1),
            // ... and the characters of a text are one character when both
            // of its ends are the same value.
            Term::Lexeme { class } if class == "TUML_SAME_ENDS" => {
                fields(v).is_some_and(|f| f.get("start") == f.get("end"))
            }
            Term::Lexeme { class } => match word(class, v) {
                Some(text) => {
                    out.push(Token {
                        text,
                        keyword: false,
                        mark: None,
                        width: None,
                        choices: Vec::new(),
                    });
                    true
                }
                None => false,
            },
            Term::Case { kind } => kind_of(v) == Some(kind.as_str()),
            Term::Layout { kind, width } => {
                out.push(Token {
                    text: String::new(),
                    keyword: true,
                    mark: Some(kind.clone()),
                    width: width.map(|w| w as usize),
                    choices: Vec::new(),
                });
                true
            }
            Term::RuleRef { rule } => match self.rules.get(rule.as_str()) {
                Some(body) => self.emit(body, v, cursors, out, depth + 1),
                None => false,
            },
            Term::Sequence { items } => {
                // A value the sequence chooses (`operator=and_operator`)
                // is checked before anything is printed, so that a layer
                // of expressions that does not fit fails at once.
                if !items.iter().all(|x| self.may_fit(x, v)) {
                    return false;
                }
                items
                    .iter()
                    .all(|x| self.emit(x, v, cursors, out, depth + 1))
            }
            // Alternatives that must fit (`? fits ?`): every layout that can
            // print the value, up to the first that need not fit, for
            // `marked` to choose from.
            Term::Alternatives { options } if options.iter().any(must_fit) => {
                let mut choices = Vec::new();
                let mut after = None;
                for x in options {
                    let mut c = cursors.clone();
                    let mut o = Vec::new();
                    if self.emit(x, v, &mut c, &mut o, depth + 1) {
                        choices.push(o);
                        after.get_or_insert(c);
                        if !must_fit(x) {
                            break;
                        }
                    }
                }
                let Some(after) = after else {
                    return false;
                };
                *cursors = after;
                if choices.len() == 1 {
                    out.extend(choices.pop().unwrap_or_default());
                } else {
                    out.push(Token {
                        text: String::new(),
                        keyword: true,
                        mark: None,
                        width: None,
                        choices,
                    });
                }
                true
            }
            Term::Alternatives { options } => options
                .iter()
                .any(|x| self.emit(x, v, cursors, out, depth + 1)),
            Term::Optional { term } => {
                if reads_object(term, &self.reads) {
                    self.emit(term, v, cursors, out, depth + 1);
                }
                true
            }
            Term::Repetition { term } => {
                if !reads_object(term, &self.reads) {
                    return true;
                }
                loop {
                    let before = cursors.clone();
                    if !self.emit(term, v, cursors, out, depth + 1) || *cursors == before {
                        return true;
                    }
                }
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => {
                let Some(value) = fields(v).and_then(|f| f.get(attribute)) else {
                    return false;
                };
                match operator {
                    AssignOperator::SetValue => {
                        !value.is_null()
                            && self.emit(term, value, &mut BTreeMap::new(), out, depth + 1)
                    }
                    AssignOperator::SetFlag => {
                        value == &Value::Bool(true) && self.emit(term, v, cursors, out, depth + 1)
                    }
                    AssignOperator::AddItem => {
                        let at = cursors.get(attribute).copied().unwrap_or(0);
                        let Some(item) = value.as_array().and_then(|a| a.get(at)) else {
                            return false;
                        };
                        cursors.insert(attribute.clone(), at + 1);
                        self.emit(term, item, &mut BTreeMap::new(), out, depth + 1)
                    }
                }
            }
        }
    }
}

impl Printer<'_> {
    /// False when `t` assigns a value that its term cannot print because
    /// it chooses other kinds or values (`#Kind` first in every
    /// alternative); true otherwise, the full check left to [`Self::emit`].
    fn may_fit(&self, t: &Term, v: &Value) -> bool {
        let Term::Assignment {
            attribute,
            operator: AssignOperator::SetValue,
            term,
        } = t
        else {
            return true;
        };
        let Some(value) = fields(v).and_then(|f| f.get(attribute)) else {
            return true;
        };
        let key = std::ptr::from_ref::<Term>(term) as usize;
        let known = self.leading.borrow().get(&key).cloned();
        let kinds = known.unwrap_or_else(|| {
            let found = self.leading(term, 0).map(std::rc::Rc::new);
            self.leading.borrow_mut().insert(key, found.clone());
            found
        });
        match kinds {
            Some(kinds) => kind_of(value).is_some_and(|k| kinds.contains(k)),
            None => true,
        }
    }

    /// The kinds or values `t` can print when each of its alternatives
    /// starts by choosing one; `None` when one does not.
    fn leading(&self, t: &Term, depth: usize) -> Option<BTreeSet<String>> {
        if depth > 8 {
            return None;
        }
        match t {
            Term::Case { kind } => Some(BTreeSet::from([kind.clone()])),
            Term::RuleRef { rule } => self.leading(self.rules.get(rule.as_str())?, depth + 1),
            Term::Sequence { items } => self.leading(items.first()?, depth + 1),
            Term::Alternatives { options } => {
                let mut all = BTreeSet::new();
                for o in options {
                    all.extend(self.leading(o, depth + 1)?);
                }
                Some(all)
            }
            _ => None,
        }
    }
}

/// Whether printing `t` reads the object: an assignment or a case in it,
/// directly or through a rule of `reads`.
fn reads_object(t: &Term, reads: &BTreeSet<&str>) -> bool {
    match t {
        Term::Assignment { .. } | Term::Case { .. } => true,
        Term::RuleRef { rule } => reads.contains(rule.as_str()),
        Term::Sequence { items } => items.iter().any(|x| reads_object(x, reads)),
        Term::Alternatives { options } => options.iter().any(|x| reads_object(x, reads)),
        Term::Optional { term } | Term::Repetition { term } => reads_object(term, reads),
        Term::Literal { .. } | Term::Lexeme { .. } | Term::Layout { .. } => false,
    }
}

/// A value written as a word of the class `class`.
fn word(class: &str, v: &Value) -> Option<String> {
    if class == "TUML_COLLECTED" {
        let c: crate::ir::Collected = serde_json::from_value(v.clone()).ok()?;
        return Some(crate::tuml::collected(&c));
    }
    let text = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    word_text(class, text)
}

/// A value written as its text (a number in digits, a truth value as
/// `true` or `false`) as a word of the class `class`; what a compiled
/// printer calls (`crate::grammar::compiled`).
pub(crate) fn word_text(class: &str, text: String) -> Option<String> {
    Some(match class {
        "STRING" => format!(
            "\"{}\"",
            text.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
        ),
        "DOCUMENTATION" => {
            let lines: Vec<&str> = text.lines().collect();
            match lines.as_slice() {
                [one] => format!("/** {one} */"),
                _ => {
                    let mut s = String::from("/**\n");
                    for l in &lines {
                        s += format!(" * {l}").trim_end();
                        s.push('\n');
                    }
                    s + " */"
                }
            }
        }
        // A description of qed's language (step 56a): each line after
        // `> `, an empty one `>`.
        "TUML_DESCRIPTION" => text
            .lines()
            .map(|l| {
                if l.is_empty() {
                    ">".to_string()
                } else {
                    format!("> {l}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // Words of qed's language (step 56a): an element named by its id
        // (`Pump.deliveredVolume` is `delivered volume`), a variable, a
        // variable after its article, a value of an enumeration, an
        // integer, a whole number not below zero, a decimal, a text in
        // quotes, a name in quotes.
        "TUML_NAME" => crate::tuml::names::words(crate::tuml::names::last_segment(&text)),
        "TUML_WORDS" => crate::tuml::names::words(&text),
        "TUML_A_WORDS" => {
            let w = crate::tuml::names::words(&text);
            format!("{} {w}", crate::naming::article(&w, false))
        }
        "TUML_LAST" => crate::tuml::names::last_segment(&text).to_string(),
        "TUML_INTEGER" | "TUML_DECIMAL" => match text.strip_prefix('-') {
            Some(abs) => format!("negative {abs}"),
            None => text,
        },
        "TUML_UNSIGNED" if text.starts_with('-') => return None,
        "TUML_UNSIGNED" => text,
        "TUML_STRING" => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        "TUML_QUOTED" => format!("\"{text}\""),
        // A formula's words (step 57): a negative number after its sign
        // (`−3`), an integer exponent in superscript (`²`, `⁻¹`).
        "TUML_MINUS" => format!("−{}", text.strip_prefix('-')?),
        "TUML_SUPERSCRIPT" => text
            .chars()
            .map(|c| match c {
                '-' => '⁻',
                '0' => '⁰',
                '1' => '¹',
                '2' => '²',
                '3' => '³',
                '4' => '⁴',
                '5' => '⁵',
                '6' => '⁶',
                '7' => '⁷',
                '8' => '⁸',
                _ => '⁹',
            })
            .collect(),
        "TUML_DURATION" => crate::tuml::names::duration_words(text.parse().ok()?),
        // A type defined in code: as it is when it is a name, in quotes
        // otherwise; an operation as words when its symbol is words
        // joined by underscores, in quotes otherwise.
        "TUML_CODE_TYPE" => {
            if text.starts_with(|c: char| c.is_ascii_uppercase())
                && text.chars().all(|c| c.is_ascii_alphanumeric())
            {
                text
            } else {
                format!("\"{text}\"")
            }
        }
        "TUML_CODE_OPERATION" => match crate::tuml::code_words(&text) {
            Some(words) => words.join(" "),
            None => format!("\"{text}\""),
        },
        // SQL's words (step 54d): a delimited identifier (`"order"`, a
        // reserved word), a string literal, a comment line by line; a quote
        // inside is doubled.
        "SQL_NAME" => format!("\"{}\"", text.replace('"', "\"\"")),
        "SQL_STRING" => format!("'{}'", text.replace('\'', "''")),
        "SQL_COMMENT" => text
            .lines()
            .map(|l| format!("-- {l}").trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n"),
        // A documentation comment of WIT (and Rust): `///` before each
        // line, alone on an empty one.
        "WIT_DOC" | "RUST_DOC" => text
            .lines()
            .map(|l| match l.trim_end() {
                "" => "///".to_string(),
                l => format!("/// {l}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // Rust inner documentation, `//!` alone on an empty line.
        "RUST_INNER_DOC" => text
            .lines()
            .map(|l| match l.trim_end() {
                "" => "//!".to_string(),
                l => format!("//! {l}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // SystemVerilog comment lines, `//` alone on an empty line.
        "SV_COMMENT" | "RUST_COMMENT" => text
            .lines()
            .map(|l| match l.trim_end() {
                "" => "//".to_string(),
                l => format!("// {l}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // A C comment or documentation comment; `*/` in the text cannot
        // end it early.
        "C_DOC" | "C_COMMENT" => {
            let open = if class == "C_DOC" { "/**" } else { "/*" };
            let mut out = vec![open.to_string()];
            for l in text.lines() {
                out.push(match l.trim_end() {
                    "" => " *".to_string(),
                    l => format!(" * {}", l.replace("*/", "*\\/")),
                });
            }
            out.push(" */".to_string());
            out.join("\n")
        }
        // A name that is not a plain identifier is quoted, as Alf's
        // unrestricted names are (`'+'`).
        // A qualified name (`Alarm::None`) is quoted part by part.
        "NAME" => text
            .split("::")
            .map(|part| {
                if is_identifier(part) {
                    part.to_string()
                } else {
                    format!("'{}'", part.replace('\'', "\\'"))
                }
            })
            .collect::<Vec<_>>()
            .join("::"),
        _ => text,
    })
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Tokens joined into text: a line after `{`, `;`, `}` and a documentation
/// comment, the lines of a block indented by two spaces; no space before
/// `,`, `;`, `)`, `]`, `.`, `->`, `::`, `..`, nor after `(`, `[`, `.`, `->`,
/// `::`, `..`, `!`; none before `(` or `[` after a value (a call, a type).
pub fn layout(tokens: &[Token]) -> String {
    let mut out = String::new();
    let mut indent = 0usize;
    let mut line_start = true;
    let mut prev: Option<&Token> = None;
    // Whether `prev` is a `-` that negates (`= -18`), not one that
    // subtracts (`a - b`): it follows no value.
    let mut negates = false;
    // Whether each open brace holds a sequence's elements (`Integer[]{1,
    // 2}`, after `]`), written on its line, rather than a block.
    let mut braces: Vec<bool> = Vec::new();
    // The token before `prev`, and the one before that: `->select x (`.
    let mut before: [Option<&Token>; 2] = [None, None];
    for t in tokens {
        let s = t.text.as_str();
        let inline = match s {
            "{" => prev.is_some_and(|p| p.text == "]"),
            "}" => braces.pop().unwrap_or(false),
            _ => false,
        };
        if s == "}" && !inline {
            indent = indent.saturating_sub(1);
            if !line_start {
                out.push('\n');
                line_start = true;
            }
        }
        if line_start {
            // A word that continues a block's statement (`} else {`).
            let continues = matches!(s, "else" | "do" | "or") && out.ends_with("}\n");
            if continues {
                out.pop();
                out.push(' ');
            } else {
                out += &"  ".repeat(indent);
            }
        } else {
            let p = prev.map_or("", |p| p.text.as_str());
            // The variable of a sequence expansion is not called:
            // `->select x (…)`.
            let expansion = s == "("
                && before[1].is_some_and(|o| o.keyword)
                && before[0].is_some_and(|a| a.text == "->");
            let no_space_before = matches!(s, "," | ";" | ")" | "]" | "." | "->" | "::" | "..")
                // A call or a multiplicity, also written as one word
                // (`Integer[0..1]`).
                || ((matches!(s, "(" | "[") || s.starts_with('['))
                    && prev.is_some_and(|p| !p.keyword || p.text == "]")
                    && !expansion)
                || (inline && (s == "}" || p == "]"))
                || matches!(p, "(" | "[" | "." | "->" | "::" | ".." | "!")
                || (p == "{" && braces.last() == Some(&true))
                || negates;
            if !no_space_before {
                out.push(' ');
            }
        }
        // A word of several lines (a documentation comment) keeps the
        // indentation of its first.
        out += &s.replace('\n', &format!("\n{}", "  ".repeat(indent)));
        line_start = false;
        let breaks =
            (matches!(s, "{" | ";" | "}") && !inline) || (!t.keyword && s.starts_with("/**"));
        if s == "{" {
            braces.push(inline);
            if !inline {
                indent += 1;
            }
        }
        if breaks {
            out.push('\n');
            line_start = true;
        }
        negates = s == "-"
            && t.keyword
            && prev.is_none_or(|p| p.keyword && !matches!(p.text.as_str(), ")" | "]" | "this"));
        before = [before[1], prev];
        prev = Some(t);
    }
    if !line_start {
        out.push('\n');
    }
    out
}
