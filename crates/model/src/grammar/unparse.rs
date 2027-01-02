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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::Value;

use crate::grammars::{AssignOperator, LayoutKind, PrintingGrammar, Term};

mod layout;
mod prose;
pub use layout::{layout, marked};
pub use prose::markdown;
use prose::{NAME, count_words, named, shortened, shown};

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
    /// How the layout makes the text fit its line, when only the layout
    /// knows its margin and width.
    pub fitted: Option<Fitted>,
    /// The layouts of an alternative that must fit (`? fits ?`), in
    /// order: the first that fits is written, else the last. Shared: the
    /// alternatives of what holds an object hold the same layouts of it.
    pub choices: Option<Rc<[Vec<Token>]>>,
}

/// A text written on lines of its own, broken where they are full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fitted {
    /// A Python docstring (`PYTHON_DOC`), of a member of a class: wrapped
    /// as after four spaces at least.
    Docstring,
    /// The docstring of a Python module (`PYTHON_MODULE_DOC`).
    ModuleDocstring,
    /// A Python text as literals, one a line (`PYTHON_PARTS`).
    Literals,
}

impl Fitted {
    /// How a word of `class` is fitted, if it is.
    fn of(class: &str) -> Option<Fitted> {
        match class {
            "PYTHON_DOC" => Some(Fitted::Docstring),
            "PYTHON_MODULE_DOC" => Some(Fitted::ModuleDocstring),
            "PYTHON_PARTS" => Some(Fitted::Literals),
            _ => None,
        }
    }

    /// `text` on lines of `max` columns after a margin of `margin`.
    fn lines(self, text: &str, margin: usize, max: usize) -> String {
        match self {
            Fitted::Docstring => super::python::docstring(text, margin.max(4), max),
            Fitted::ModuleDocstring => super::python::docstring(text, margin, max),
            Fitted::Literals => super::python::literals(text, margin, max),
        }
    }
}

/// The text of `value` printed by the rule `rule` of `g`: laid out by the
/// grammar's marks when it has any (step 54d), else by [`layout`].
pub fn print(g: &PrintingGrammar, rule: &str, value: &Value) -> Result<String, String> {
    let g = &*super::printing::as_printed(g);
    Ok(laid_out(g, &tokens(g, rule, value)?))
}

/// The text of `value` printed by one term of `g`, an element of a list say
/// (step 50).
pub fn print_term(g: &PrintingGrammar, term: &Term, value: &Value) -> Result<String, String> {
    let printed = super::printing::as_printed(g);
    let mut out = Vec::new();
    match Printer::new(&printed)?.whole(term, value, &mut out) {
        true => Ok(laid_out(&printed, &out)),
        false => Err(format!("no rule can print this {}", describe(value))),
    }
}

fn laid_out(g: &PrintingGrammar, tokens: &[Token]) -> String {
    if g.rules.iter().any(|r| has_marks(&r.body)) {
        marked(
            tokens,
            g.indentation.unwrap_or(2) as usize,
            g.width.unwrap_or(100) as usize,
        )
    } else {
        layout(tokens)
    }
}

fn has_marks(t: &Term) -> bool {
    match t {
        Term::Layout { .. } => true,
        Term::Sequence { items } => items.iter().any(has_marks),
        Term::Alternatives { options } => options.iter().any(has_marks),
        Term::Optional { term } | Term::Repetition { term } | Term::Assignment { term, .. } => {
            has_marks(term)
        }
        Term::Literal { .. }
        | Term::Lexeme { .. }
        | Term::RuleRef { .. }
        | Term::Case { .. }
        | Term::Expectation { .. } => false,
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

/// The tokens of `value` printed by the rule `rule` of `g`.
pub fn tokens(g: &PrintingGrammar, rule: &str, value: &Value) -> Result<Vec<Token>, String> {
    let g = &*super::printing::as_printed(g);
    let p = Printer::new(g)?;
    let body = p.rules.get(rule).ok_or(format!("no rule {rule}"))?;
    let mut out = Vec::new();
    let mut cursors = BTreeMap::new();
    if p.emit(body, value, &mut cursors, &mut out, 0) && all_taken(value, &cursors) {
        Ok(out)
    } else {
        Err(format!(
            "the rule {rule} cannot print this {}",
            describe(value)
        ))
    }
}

/// The lists a term takes items from itself (`x+=…`), so that a
/// repetition that takes none still has them printed whole.
fn taken_from(t: &Term) -> Vec<&str> {
    match t {
        Term::Assignment {
            attribute,
            operator: AssignOperator::AddItem,
            ..
        } => vec![attribute.as_str()],
        Term::Sequence { items } => items.iter().flat_map(taken_from).collect(),
        Term::Alternatives { options } => options.iter().flat_map(taken_from).collect(),
        Term::Optional { term } | Term::Repetition { term } => taken_from(term),
        _ => Vec::new(),
    }
}

/// How many items were taken from each list of an object, by its attribute.
type Cursors<'a> = BTreeMap<&'a str, usize>;

/// Whether each list of `v` that items were taken from has none left.
fn all_taken(v: &Value, cursors: &Cursors<'_>) -> bool {
    cursors.iter().all(|(attribute, at)| {
        fields(v)
            .and_then(|f| f.get(*attribute))
            .and_then(Value::as_array)
            .is_none_or(|items| items.len() == *at)
    })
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

/// The tokens of an object by the addresses of its rule and of itself; none
/// when the rule does not fit it.
type Written = HashMap<(usize, usize), Option<Rc<[Token]>>>;

struct Printer<'a> {
    rules: BTreeMap<&'a str, &'a Term>,
    /// Rules whose printing reads the object (an assignment or a case,
    /// directly or through rules named without assignment).
    reads: BTreeSet<&'a str>,
    /// What [`Self::leading`] found for each term already asked about, by
    /// the term's address in the grammar.
    leading: std::cell::RefCell<BTreeMap<usize, Option<Rc<BTreeSet<String>>>>>,
    /// What [`Self::whole`] wrote of each object with each rule, by their
    /// addresses, or that the rule does not fit: the layouts of what holds
    /// an object each write it, and so on inside, which would double the
    /// work at every level.
    written: std::cell::RefCell<Written>,
    /// The classes of words the grammar defines (step 50), each with its
    /// words once one was printed.
    own: BTreeMap<&'a str, (&'a str, std::cell::OnceCell<Option<super::words::Words>>)>,
}

/// How deep terms nest on one object: a grammar that recurses without
/// reading anything is refused instead of looping. Each object counts from
/// nothing, so a value may nest as deep as a text may ([`crate::tuml::NESTING`]).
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
            written: std::cell::RefCell::default(),
            own: g
                .classes
                .iter()
                .map(|c| {
                    (
                        c.name.as_str(),
                        (c.pattern.as_str(), std::cell::OnceCell::new()),
                    )
                })
                .collect(),
        })
    }

    /// Prints `t` for the object `v`, appending to `out`; false (with `out`
    /// and `cursors` as they were) when it does not fit.
    fn emit(
        &self,
        t: &'a Term,
        v: &Value,
        cursors: &mut Cursors<'a>,
        out: &mut Vec<Token>,
        depth: usize,
    ) -> bool {
        crate::clock::look();
        if depth > DEPTH {
            return false;
        }
        // These take no item, and write nothing when they do not fit.
        let whole = matches!(
            t,
            Term::Literal { .. }
                | Term::Lexeme { .. }
                | Term::Case { .. }
                | Term::Layout { .. }
                | Term::Expectation { .. }
                | Term::Assignment {
                    operator: AssignOperator::SetValue,
                    ..
                }
        );
        if whole {
            return self.emit_inner(t, v, cursors, out, depth);
        }
        let saved = (cursors.clone(), out.len());
        let ok = self.emit_inner(t, v, cursors, out, depth);
        if !ok {
            *cursors = saved.0;
            out.truncate(saved.1);
        }
        ok
    }

    /// Prints another object, `v`, with cursors and a depth of its own: it fits only when every list it
    /// takes items from is printed whole, since a printing loses nothing
    /// (step 56a).
    fn whole(&self, t: &'a Term, v: &Value, out: &mut Vec<Token>) -> bool {
        // A word is written faster than looked up.
        if matches!(t, Term::Lexeme { .. } | Term::Literal { .. }) {
            return self.emit(t, v, &mut BTreeMap::new(), out, 0);
        }
        let key = (
            std::ptr::from_ref(t) as usize,
            std::ptr::from_ref(v) as usize,
        );
        let known = self.written.borrow().get(&key).cloned();
        let made = known.unwrap_or_else(|| {
            let (mut own, mut cursors) = (Vec::new(), BTreeMap::new());
            let fits = self.emit(t, v, &mut cursors, &mut own, 0) && all_taken(v, &cursors);
            let made = fits.then(|| own.into());
            self.written.borrow_mut().insert(key, made.clone());
            made
        });
        match made {
            Some(tokens) => {
                out.extend_from_slice(&tokens);
                true
            }
            None => false,
        }
    }

    /// The items of a sequence in turn. A repetition takes all it can, then
    /// gives items back one at a time while what follows it does not fit:
    /// `{ "," items+=x } "and" items+=x` writes `a, b and c` (step 56a).
    fn sequence(
        &self,
        items: &'a [Term],
        v: &Value,
        cursors: &mut Cursors<'a>,
        out: &mut Vec<Token>,
        depth: usize,
    ) -> bool {
        let Some((first, rest)) = items.split_first() else {
            return true;
        };
        let Term::Repetition { term } = first else {
            return self.emit(first, v, cursors, out, depth + 1)
                && self.sequence(rest, v, cursors, out, depth);
        };
        if rest.is_empty() || !reads_object(term, &self.reads) {
            return self.emit(first, v, cursors, out, depth + 1)
                && self.sequence(rest, v, cursors, out, depth);
        }
        for a in taken_from(term) {
            cursors.entry(a).or_insert(0);
        }
        let mut states = vec![(cursors.clone(), out.len())];
        loop {
            let before = cursors.clone();
            if !self.emit(term, v, cursors, out, depth + 1) {
                break;
            }
            states.push((cursors.clone(), out.len()));
            // A round that took nothing is written once, as before.
            if *cursors == before {
                break;
            }
        }
        while let Some((c, len)) = states.pop() {
            *cursors = c;
            out.truncate(len);
            if self.sequence(rest, v, cursors, out, depth) {
                return true;
            }
        }
        false
    }

    fn emit_inner(
        &self,
        t: &'a Term,
        v: &Value,
        cursors: &mut Cursors<'a>,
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
                    fitted: None,
                    choices: None,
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
            // ... and the truth true (step 56a).
            Term::Lexeme { class } if class == "TUML_TRUE" => v.as_bool() == Some(true),
            // ... and a source of a mapping names its object otherwise
            // than by its class (`a Unit (the part)`).
            Term::Lexeme { class } if class == "TUML_OWN_VARIABLE" => {
                fields(v).is_some_and(|f| match (f.get("class"), f.get("variable")) {
                    (Some(Value::String(c)), Some(Value::String(x))) => {
                        *x != crate::tuml::transformation::variable(c)
                    }
                    _ => false,
                })
            }
            // A word of the grammar's own class is one of its pattern, or
            // what is written would not read back.
            Term::Lexeme { class } if self.own.contains_key(class.as_str()) => {
                let (pattern, words) = &self.own[class.as_str()];
                let words = words.get_or_init(|| {
                    let p = super::words::pattern(pattern).ok()?;
                    super::words::Words::new(&p).ok()
                });
                match (word("WORD", v), words) {
                    (Some(text), Some(w)) if w.holds(&text) => {
                        out.push(Token {
                            text,
                            keyword: false,
                            mark: None,
                            width: None,
                            fitted: None,
                            choices: None,
                        });
                        true
                    }
                    _ => false,
                }
            }
            Term::Lexeme { class } => match word(class, v) {
                Some(text) => {
                    out.push(Token {
                        text,
                        keyword: false,
                        mark: None,
                        width: None,
                        fitted: Fitted::of(class),
                        choices: None,
                    });
                    true
                }
                None => false,
            },
            Term::Case { kind } => kind_of(v) == Some(kind.as_str()),
            Term::Expectation { .. } => true,
            Term::Layout { kind, width } => {
                out.push(Token {
                    text: String::new(),
                    keyword: true,
                    mark: Some(kind.clone()),
                    width: width.map(|w| w as usize),
                    fitted: None,
                    choices: None,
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
                self.sequence(items, v, cursors, out, depth)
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
                        fitted: None,
                        choices: Some(choices.into()),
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
                for a in taken_from(term) {
                    cursors.entry(a).or_insert(0);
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
                // `x=ABSENT` prints nothing and fits an attribute with no
                // value (step 56a).
                if matches!(&**term, Term::Lexeme { class } if class == "ABSENT") {
                    return fields(v).is_some_and(|f| f.get(attribute).is_none_or(Value::is_null));
                }
                let Some(value) = fields(v).and_then(|f| f.get(attribute)) else {
                    return false;
                };
                match operator {
                    // A word assigned (`what="operation"`) is written for
                    // that value only (step 56b).
                    AssignOperator::SetValue if matches!(&**term, Term::Literal { .. }) => {
                        matches!(&**term, Term::Literal { text } if value.as_str() == Some(text))
                            && self.whole(term, value, out)
                    }
                    AssignOperator::SetValue => !value.is_null() && self.whole(term, value, out),
                    AssignOperator::SetFlag => {
                        value == &Value::Bool(true) && self.emit(term, v, cursors, out, depth + 1)
                    }
                    // `x+=END` prints nothing and fits when no item of the
                    // list is left: where a list must end (step 56a).
                    AssignOperator::AddItem if matches!(&**term, Term::Lexeme { class } if class == "END") =>
                    {
                        let at = cursors.get(attribute.as_str()).copied().unwrap_or(0);
                        value.as_array().is_some_and(|a| a.len() == at)
                    }
                    AssignOperator::AddItem => {
                        let at = cursors.get(attribute.as_str()).copied().unwrap_or(0);
                        let Some(item) = value.as_array().and_then(|a| a.get(at)) else {
                            return false;
                        };
                        cursors.insert(attribute, at + 1);
                        self.whole(term, item, out)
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
            let found = self.leading(term, 0).map(Rc::new);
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
        Term::Literal { .. }
        | Term::Lexeme { .. }
        | Term::Layout { .. }
        | Term::Expectation { .. } => false,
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
        "TUML_NAME" | "TUML_NAME_SHORT" => {
            crate::tuml::names::words(crate::tuml::names::last_segment(&text))
        }
        "TUML_WORDS" | "TUML_WORDS_SHORT" | "TUML_EACH" => crate::tuml::names::words(&text),
        "TUML_A_WORDS" => {
            let w = crate::tuml::names::words(&text);
            format!("{} {w}", crate::naming::article(&w, false))
        }
        "TUML_LAST" => crate::tuml::names::last_segment(&text).to_string(),
        // Words of transformations (step 56a): a class after its article
        // (`an Order`), and a text, or a new line or a blank line in
        // words.
        // What only a reader reads.
        "TUML_NO_STATES" => return None,
        "TUML_FALSE" if text != "false" => return None,
        // In a question (step 55), a name with a capital letter.
        "TUML_CLASS" if !text.starts_with(|c: char| c.is_ascii_uppercase()) => return None,
        "TUML_A_CLASS" => format!("{} {text}", crate::naming::article(&text, false)),
        "TUML_TEXT" if text == "\n" => "a new line".to_string(),
        "TUML_TEXT" if text == "\n\n" => "a blank line".to_string(),
        "TUML_PLAIN_TEXT" if text == "\n" || text == "\n\n" => return None,
        "TUML_TEXT" | "TUML_PLAIN_TEXT" => {
            format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
        }
        "TUML_INTEGER" | "TUML_DECIMAL" => match text.strip_prefix('-') {
            Some(abs) => format!("negative {abs}"),
            None => text,
        },
        "TUML_UNSIGNED" if text.starts_with('-') => return None,
        "TUML_UNSIGNED" => text,
        "TUML_STRING" => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        "TUML_QUOTED" | "TUML_QUOTED_WORDS" | "TUML_REQUIREMENT_NAME" => format!("\"{text}\""),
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
        // Words of summaries (step 64a): a count in words up to ten, at the
        // start of a sentence too; a name people gave, in quotes unless it
        // is one plain word, so that it never reads as a part of the
        // sentence; prose on one line; a line of a list, and the same in
        // Markdown.
        "COUNT" => count_words(&text),
        "COUNT_FIRST" => {
            let mut c = count_words(&text);
            if let Some(first) = c.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            c
        }
        "NAMED" => named(&text),
        "QUOTED" => format!("\"{}\"", shown(&shortened(&text, NAME)).replace('"', "'")),
        "PHRASE" => {
            let text = shortened(text.trim_end_matches('.'), 3 * NAME);
            format!("\"{}\"", shown(&text).replace('"', "'"))
        }
        "PROSE" => shown(text.trim_end_matches('.')),
        "LINE" => shown(&text),
        "MARKDOWN" => markdown(&shown(&text)),
        // SQL's words (step 54d): a delimited identifier (`"order"`, a
        // reserved word), a string literal, a comment line by line; a quote
        // inside is doubled.
        "SQL_NAME" => format!("\"{}\"", text.replace('"', "\"\"")),
        "SQL_STRING" => format!("'{}'", text.replace('\'', "''")),
        // A text of a STEP file (step 50): ASCII, the rest by escapes.
        "STEP_STRING" => super::step_text::written(&text),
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
        // Python's words (step 60g): a string literal; a docstring and a
        // long text are fitted to their lines by the layout ([`Fitted`]).
        // An integer as clippy (pedantic) asks: from six digits on, its
        // digits grouped by three (`240_000`), as rustfmt leaves them.
        "RUST_INT" => grouped(&text),
        // A literal in quotes, and a raw one with as many `#` as it takes
        // for no quote of the text to end it.
        "RUST_STRING" => format!("{text:?}"),
        "RUST_RAW" => {
            let run = |after: &str| after.chars().take_while(|&c| c == '#').count();
            let most = text.split('"').skip(1).map(run).max().unwrap_or(0);
            let hashes = "#".repeat(most + 1);
            format!("r{hashes}\"{text}\"{hashes}")
        }
        "PYTHON_STRING" => crate::grammar::python::literal(&text),
        "PYTHON_PATTERN" => crate::grammar::python::pattern(&text),
        // TypeScript's words (step 60g): a name of several words, given in
        // snake case (`check_all`), as JavaScript writes it; a string literal, and documentation
        // comments wrapped to lines of 80 columns, of a definition and of a
        // member (after two spaces).
        "CAMEL_NAME" => crate::grammar::typescript::camel(&text),
        "TYPESCRIPT_STRING" => crate::grammar::typescript::literal(&text),
        "TYPESCRIPT_DOC" => crate::grammar::typescript::doc(&text, 0),
        "TYPESCRIPT_MEMBER_DOC" => crate::grammar::typescript::doc(&text, 2),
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

/// An integer from six digits on with its digits grouped by three.
fn grouped(number: &str) -> String {
    let (sign, digits) = match number.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", number),
    };
    let mut out = sign.to_string();
    for (i, c) in digits.chars().enumerate() {
        if digits.len() > 5 && i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    out
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repetition gives items back to what follows it: the last item of
    /// a list is written after `and` (step 56a).
    #[test]
    fn repetitions_give_items_back() {
        let g = crate::grammar::printing::parse_ebnf(
            "lists",
            "list = items+=WORD { \",\" items+=WORD } \"and\" items+=WORD | items+=WORD ;",
        )
        .unwrap();
        let list = |items: &[&str]| serde_json::json!({ "items": items });
        assert_eq!(print(&g, "list", &list(&["a"])).unwrap(), "a\n");
        assert_eq!(print(&g, "list", &list(&["a", "b"])).unwrap(), "a and b\n");
        assert_eq!(
            print(&g, "list", &list(&["a", "b", "c"])).unwrap(),
            "a, b and c\n"
        );
    }

    /// A layout inside another counts what follows the outer one on its
    /// line: `a(b c)` is broken when what comes after it passes the width.
    #[test]
    fn an_inner_layout_counts_what_follows_the_outer() {
        let g = crate::grammar::printing::parse_ebnf(
            "calls",
            "? width 20 ?
             line = call \"=\" end=WORD ;
             call = name=WORD ? glue ? \"(\" ? glue ? items ? glue ? \")\" ;
             items = ? fits ? ? group ? items+=WORD { items+=WORD } ? end ?
                   | ? newline ? ? indent ? { items+=WORD ? newline ? } ? dedent ? ;",
        )
        .unwrap();
        let line = |end: &str| {
            let value = serde_json::json!({ "name": "aaaaaaaa", "items": ["b", "c"], "end": end });
            print(&g, "line", &value).unwrap()
        };
        assert_eq!(line("d"), "aaaaaaaa(b c) = d");
        assert_eq!(line("defghi"), "aaaaaaaa(\n  b\n  c\n) = defghi");
    }

    /// A layout that ends its line is not measured with the next one: `f(a)`
    /// stays on its line before a call too long for one.
    #[test]
    fn a_layout_that_ends_its_line_does_not_count_the_next() {
        let g = crate::grammar::printing::parse_ebnf(
            "calls",
            "? width 20 ?
             calls = { items+=call } ;
             call = ? fits ? \"f(\" ? glue ? name=WORD ? glue ? \")\" ? newline ?
                  | \"f(\" ? newline ? ? indent ? name=WORD ? newline ? ? dedent ? \")\" ? newline ? ;",
        )
        .unwrap();
        let calls =
            serde_json::json!({ "items": [{ "name": "a" }, { "name": "bbbbbbbbbbbbbbbbbb" }] });
        assert_eq!(
            print(&g, "calls", &calls).unwrap(),
            "f(a)\nf(\n  bbbbbbbbbbbbbbbbbb\n)\n"
        );
    }
}
