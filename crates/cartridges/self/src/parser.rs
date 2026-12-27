//! A printing grammar compiled into a parser (step 56b): the grammar that
//! prints a metamodel's objects read in reverse, one function per rule,
//! each deciding from the next words what the grammar wrote, as
//! `qed_model::grammar::reading` decides (at most two words ahead, never
//! going back). The classes of words are read by the model's own parser
//! (`qed_model::tuml::syntax::reading`), which also checks each object
//! made.
//!
//! An object is read into its parts (a field for each attribute of the
//! class, or of all the kinds of an abstract class, and the kind chosen
//! by `#Kind`), then made. A rule that returns the class of its caller
//! fills the caller's parts; one assigned (`operations+=operation`) reads
//! an object of its own.

use std::collections::BTreeMap;
use std::fmt::Write;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_model::grammar::reading::{
    Atom, Decision, LOOKAHEAD, Reading, items, reader, refs, symbol,
};
use qed_model::grammars::{AssignOperator, PrintingGrammar, Term};
use qed_model::structure::{Base, Field, Shape, Structure};

/// The longest line rustfmt leaves alone.
const WIDTH: usize = 100;

/// A field of the parts of an object: its Rust name, its value's Rust
/// type, how many, and the kinds that have it.
#[derive(Clone)]
struct Part {
    rust: String,
    ty: String,
    shape: Shape,
}

/// The parts of a class: its fields, and for an abstract class its kinds
/// with their fields; or why the class cannot be read.
type ClassParts = Result<Parts, String>;

struct Parts {
    fields: BTreeMap<String, Part>,
    order: Vec<String>,
    kinds: Option<Vec<(String, Vec<String>)>>,
}

struct Compiler<'g> {
    g: &'g PrintingGrammar,
    reading: Reading<'g>,
    rules: BTreeMap<&'g str, (&'g Term, String)>,
    parts: BTreeMap<String, ClassParts>,
    out: String,
    depth: usize,
    /// Whether the rule being compiled is the first one, whose objects
    /// read recover after an error.
    entry: bool,
    /// The rules whose objects the repetition being compiled of the first
    /// rule reads: after an error in one, reading resumes at any of them.
    turns: Vec<String>,
    /// The rules that read an object of their own, with the class read.
    objects: BTreeMap<String, String>,
}

fn value_type(f: &Field) -> Result<String, String> {
    Ok(match f.base {
        Base::TruthValue => "bool".into(),
        Base::Integer => "i64".into(),
        Base::DecimalNumber | Base::TextValue | Base::IdentifierValue => "String".into(),
        Base::Named => f
            .named
            .clone()
            .ok_or_else(|| format!("{} names no class", f.name))?,
    })
}

impl<'g> Compiler<'g> {
    fn new(g: &'g PrintingGrammar, structure: &Structure) -> Result<Self, String> {
        let mut rules = BTreeMap::new();
        for r in &g.rules {
            let class = r
                .returns
                .clone()
                .ok_or_else(|| format!("rule {} returns no class", r.name))?;
            rules.insert(r.name.as_str(), (&r.body, class));
        }
        let mut parts: BTreeMap<String, ClassParts> = BTreeMap::new();
        for r in &structure.records {
            let mut p = Parts {
                fields: BTreeMap::new(),
                order: Vec::new(),
                kinds: None,
            };
            let add = |p: &mut Parts, f: &Field| -> Result<(), String> {
                if f.boxed {
                    return Err(format!("{} is boxed, which is not read yet", f.name));
                }
                let part = Part {
                    rust: rust_ident(&snake(&f.name)),
                    ty: value_type(f)?,
                    shape: f.shape.clone(),
                };
                match p.fields.get(&f.name) {
                    Some(x) if x.ty != part.ty || x.shape != part.shape => Err(format!(
                        "the kinds of {} have {} of two types",
                        r.name, f.name
                    )),
                    Some(_) => Ok(()),
                    None => {
                        p.order.push(f.name.clone());
                        p.fields.insert(f.name.clone(), part);
                        Ok(())
                    }
                }
            };
            // A class whose parts cannot be read is refused where it is
            // read only.
            let made = if r.union {
                let mut kinds = Vec::new();
                let mut made = Ok(());
                for v in &r.variants {
                    for f in &v.fields {
                        made = made.and_then(|()| add(&mut p, f));
                    }
                    kinds.push((
                        v.name.clone(),
                        v.fields.iter().map(|f| f.name.clone()).collect(),
                    ));
                }
                p.kinds = Some(kinds);
                made
            } else {
                r.fields.iter().try_for_each(|f| add(&mut p, f))
            };
            parts.insert(r.name.clone(), made.map(|()| p));
        }
        Ok(Compiler {
            g,
            reading: Reading::new(g),
            rules,
            parts,
            out: String::new(),
            depth: 0,
            entry: false,
            turns: Vec::new(),
            objects: BTreeMap::new(),
        })
    }

    fn line(&mut self, text: &str) {
        let pad = "    ".repeat(self.depth);
        let _ = writeln!(self.out, "{pad}{text}");
    }

    fn class_of(&self, rule: &str) -> Result<&str, String> {
        self.rules
            .get(rule)
            .map(|r| r.1.as_str())
            .ok_or_else(|| format!("no rule {rule}"))
    }

    /// The parts of `class`, or why it cannot be read.
    fn class_parts(&self, class: &str) -> Result<&Parts, String> {
        match self.parts.get(class) {
            Some(Ok(p)) => Ok(p),
            Some(Err(e)) => Err(format!("{class}: {e}")),
            None => Err(format!("no class {class}")),
        }
    }

    fn part(&self, class: &str, attribute: &str) -> Result<Part, String> {
        self.class_parts(class)?
            .fields
            .get(attribute)
            .cloned()
            .ok_or_else(|| format!("{class} has no attribute {attribute}"))
    }

    /// Code that reads `items` into the parts `p` of a `class`; `last`
    /// when they end the first rule.
    fn items(&mut self, items: &[&Term], class: &str, last: bool) -> Result<(), String> {
        let end = items
            .iter()
            .rposition(|t| !matches!(t, Term::Layout { .. }))
            .unwrap_or(0);
        // What the next part is called in an error.
        let mut called: Option<&str> = None;
        let mut i = 0;
        while let Some(t) = items.get(i) {
            i += 1;
            match t {
                Term::Layout { .. } => continue,
                Term::Expectation { what } => {
                    called = Some(what);
                    continue;
                }
                Term::Literal { text } => {
                    if text == "-"
                        && let Some(Term::Assignment {
                            attribute,
                            operator: AssignOperator::AddItem,
                            term,
                        }) = items.get(i)
                        && let Term::RuleRef { rule } = &**term
                        && !self.reading.is_parsed(rule)
                    {
                        i += 1;
                        self.item_read(attribute, rule, called.take(), class)?;
                        continue;
                    }
                    self.line(&match (symbol(text), called.take()) {
                        (_, None) => read_word(text),
                        (Some(t), Some(what)) => {
                            format!("r.symbol_called(Tok::{t}, {what:?})?;")
                        }
                        (None, Some(what)) => format!("r.keyword_called({text:?}, {what:?})?;"),
                    });
                    continue;
                }
                _ => {}
            }
            if let Some(what) = called {
                return Err(format!("{what:?} calls a part that is not a word"));
            }
            self.term(t, class, last && i > end)?;
        }
        Ok(())
    }

    /// Code that reads an item of a list (`"-" items+=item`), which
    /// recovers after an error at the next one.
    fn item_read(
        &mut self,
        attribute: &str,
        rule: &str,
        called: Option<&str>,
        class: &str,
    ) -> Result<(), String> {
        let part = self.part(class, attribute)?;
        let of = self.class_of(rule)?.to_string();
        if of != part.ty {
            return Err(format!(
                "{attribute} holds a {}, {rule} reads a {of}",
                part.ty
            ));
        }
        if let Some(what) = called {
            self.line(&format!("r.dash_called({what:?})?;"));
        }
        self.line(&format!("r.item(read_{rule}, &mut p.{})?;", part.rust));
        self.objects.insert(rule.to_string(), of);
        Ok(())
    }

    fn term(&mut self, t: &Term, class: &str, last: bool) -> Result<(), String> {
        match t {
            Term::Layout { .. } | Term::Expectation { .. } => {}
            Term::Literal { text } => self.line(&read_word(text)),
            Term::Case { kind } => {
                if self.class_parts(class)?.kinds.is_none() {
                    return Err(format!("#{kind} chooses a kind of {class}, which has none"));
                }
                self.line(&format!("p.kind = Some({class}Kind::{kind});"));
            }
            Term::Lexeme { class: c } if self.reading.is_test(c) => {}
            Term::Lexeme { class: c } => self.line(&format!("r.word(class::{c}, &mut ())?;")),
            Term::Sequence { items } => {
                let items: Vec<&Term> = items.iter().collect();
                self.items(&items, class, last)?;
            }
            Term::Alternatives { options } => {
                let choice = self.reading.choice(options)?;
                self.items(&choice.prefix, class, false)?;
                self.decision(&choice.decision, &choice.rests, class)?;
            }
            Term::Optional { term } => {
                let test = self.tests(&self.reading.starts(term)?)?;
                self.line(&format!("if {test} {{"));
                self.depth += 1;
                self.items(&items(term), class, false)?;
                self.depth -= 1;
                self.line("}");
            }
            Term::Repetition { term } => {
                let test = if last {
                    "!r.at_end()".to_string()
                } else {
                    self.tests(&self.reading.starts(term)?)?
                };
                self.line(&format!("while {test} {{"));
                self.depth += 1;
                if self.entry {
                    let mut rules = Vec::new();
                    refs(term, &mut rules);
                    self.turns = rules.into_iter().map(String::from).collect();
                }
                self.items(&items(term), class, false)?;
                self.turns.clear();
                self.depth -= 1;
                self.line("}");
            }
            Term::RuleRef { rule } if self.reading.is_parsed(rule) => {
                self.line(&format!("r.{rule}(&mut ())?;"));
            }
            Term::RuleRef { rule } => {
                let of = self.class_of(rule)?;
                if of != class {
                    return Err(format!("{rule} reads a {of} into a {class}"));
                }
                self.line(&format!("r_{rule}(r, p)?;"));
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => self.assignment(attribute, operator, term, class)?,
        }
        Ok(())
    }

    fn assignment(
        &mut self,
        attribute: &str,
        operator: &AssignOperator,
        term: &Term,
        class: &str,
    ) -> Result<(), String> {
        if matches!(term, Term::Lexeme { class } if self.reading.is_test(class)) {
            return Ok(());
        }
        let part = self.part(class, attribute)?;
        let set = |v: &str| match operator {
            AssignOperator::AddItem => format!("p.{}.push({v});", part.rust),
            _ => format!("p.{} = Some({v});", part.rust),
        };
        match (operator, term) {
            (AssignOperator::SetFlag, Term::Literal { text }) => {
                self.line(&read_word(text));
                self.line(&format!("p.{} = Some(true);", part.rust));
            }
            (AssignOperator::SetFlag, _) => {
                return Err(format!(
                    "{attribute}: a flag of more than a word is not read"
                ));
            }
            (_, Term::Lexeme { class: c }) => {
                let read = if part.ty == "i64" { "number" } else { "word" };
                self.line(&format!("r.{read}(class::{c}, &mut p.{})?;", part.rust));
            }
            (_, Term::Literal { text }) => {
                self.line(&read_word(text));
                self.line(&set(&format!("{text:?}.to_string()")));
            }
            (_, Term::RuleRef { rule }) if self.reading.is_parsed(rule) => {
                self.line(&format!("r.{rule}(&mut p.{})?;", part.rust));
            }
            (_, Term::RuleRef { rule }) => {
                let of = self.class_of(rule)?.to_string();
                if of != part.ty {
                    return Err(format!(
                        "{attribute} holds a {}, {rule} reads a {of}",
                        part.ty
                    ));
                }
                self.object_read(rule, &of, &set("v"))?;
            }
            _ => return Err(format!("{attribute}: this term is not read yet")),
        }
        Ok(())
    }

    /// Code that reads an object with `rule`, then `set`s it to `v`.
    fn object_read(&mut self, rule: &str, class: &str, set: &str) -> Result<(), String> {
        self.objects.insert(rule.to_string(), class.to_string());
        let read = if self.entry {
            let starts = starts_name(if self.turns.len() > 1 { "part" } else { rule });
            format!("r.resume({starts}, read_{rule})?")
        } else {
            format!("read_{rule}(r)?")
        };
        self.line(&format!("if let Some(v) = {read} {{"));
        self.depth += 1;
        self.line(set);
        self.depth -= 1;
        self.line("}");
        Ok(())
    }

    /// The functions that read an object of their own, and for those of
    /// the first rule the words they begin with, where reading resumes.
    fn object_functions(&mut self, entry: &str) -> Result<(), String> {
        let objects = std::mem::take(&mut self.objects);
        for (rule, class) in &objects {
            self.line("");
            self.line(&format!(
                "fn read_{rule}(r: &mut Reader) -> Result<Option<{class}>, Error> {{"
            ));
            self.depth += 1;
            self.line("let at = r.begin();");
            self.line(&format!("let mut q = {class}Parts::default();"));
            self.line(&format!("r_{rule}(r, &mut q)?;"));
            self.line("r.made(q, at)");
            self.depth -= 1;
            self.line("}");
        }
        let entry_body = self.rules.get(entry).map(|r| r.0);
        // The rules read alone, and those a repetition chooses between.
        let mut alone = Vec::new();
        let mut parts = Vec::new();
        for t in entry_body.map(items).unwrap_or_default() {
            let mut used = Vec::new();
            refs(t, &mut used);
            used.retain(|r| objects.contains_key(*r));
            if matches!(t, Term::Repetition { .. }) && used.len() > 1 {
                parts = used;
            } else {
                used.retain(|r| !alone.contains(r));
                alone.extend(used);
            }
        }
        for rule in &alone {
            let words = self.first_words(&[rule])?;
            let of = if rule.starts_with(['a', 'e', 'i', 'o', 'u']) {
                format!("an {rule}")
            } else {
                format!("a {rule}")
            };
            self.starts(rule, &of, &words);
        }
        if !parts.is_empty() {
            let words = self.first_words(&parts)?;
            self.starts("part", &format!("a part ({})", parts.join(", ")), &words);
        }
        Ok(())
    }

    /// The words the objects of `rules` begin with.
    fn first_words(&self, rules: &[&str]) -> Result<Vec<String>, String> {
        let mut words = Vec::new();
        for rule in rules {
            let starts = self.reading.starts(&Term::RuleRef {
                rule: rule.to_string(),
            })?;
            words.extend(starts.into_iter().filter_map(|a| match a {
                Atom::Word(w) => Some(format!("{w:?}")),
                Atom::Class(_) => None,
            }));
        }
        Ok(words)
    }

    /// The constant of the words `of`, objects of the rule `name`, begin
    /// with.
    fn starts(&mut self, name: &str, of: &str, words: &[String]) {
        // The items of a list resume at the next item, not by their words.
        if !self.out.contains(&starts_name(name)) {
            return;
        }
        self.line("");
        self.line(&format!(
            "/// The words {of} begins with: where reading resumes after an error."
        ));
        let all = words.join(", ");
        let one = format!("const {}: &[&str] = &[{all}];", starts_name(name));
        // As rustfmt lays an array out: on a line up to 60 characters,
        // short items packed on the lines after, long ones each on its own.
        if all.len() <= 60 && one.len() <= WIDTH {
            self.line(&one);
        } else {
            self.line(&format!("const {}: &[&str] = &[", starts_name(name)));
            self.depth += 1;
            let short = words.iter().all(|w| w.len() <= 10);
            let mut packed = String::new();
            for w in words {
                if !packed.is_empty() && (!short || packed.len() + w.len() + 6 > WIDTH) {
                    self.line(&packed);
                    packed.clear();
                }
                if !packed.is_empty() {
                    packed.push(' ');
                }
                packed += &format!("{w},");
            }
            self.line(&packed);
            self.depth -= 1;
            self.line("];");
        }
    }

    /// The test that the next words begin one of `atoms`.
    fn tests(&self, atoms: &[Atom]) -> Result<String, String> {
        atoms
            .iter()
            .map(|a| self.test(0, a))
            .collect::<Result<Vec<_>, _>>()
            .map(|t| t.join(" || "))
    }

    fn test(&self, offset: usize, a: &Atom) -> Result<String, String> {
        Ok(match (offset, a) {
            (0, Atom::Word(w)) => match symbol(w) {
                Some(t) => format!("r.at(Tok::{t})"),
                None => format!("r.is({w:?})"),
            },
            (k, Atom::Word(w)) => match symbol(w) {
                Some(t) => format!("r.at_ahead({k}, Tok::{t})"),
                None => format!("r.is_at({k}, {w:?})"),
            },
            (0, Atom::Class(c)) => format!("r.starts(class::{c})"),
            (k, Atom::Class(c)) if reader(self.g).ahead.contains(&c.as_str()) => {
                format!("r.starts_at({k}, class::{c})")
            }
            (_, Atom::Class(c)) => {
                return Err(format!("the class {c} is tested past the next word"));
            }
        })
    }

    fn decision(&mut self, d: &Decision, rests: &[Vec<&Term>], class: &str) -> Result<(), String> {
        let Decision::Test {
            offset,
            tests,
            default,
            expected,
            there,
        } = d
        else {
            return match d {
                Decision::Take(i) => self.items(&rests[*i], class, false),
                _ => Err("alternatives that share their first words are not read yet".into()),
            };
        };
        for (n, (atoms, sub)) in tests.iter().enumerate() {
            let test = atoms
                .iter()
                .map(|a| self.test(*offset, a))
                .collect::<Result<Vec<_>, _>>()?
                .join(" || ");
            if n == 0 {
                self.line(&format!("if {test} {{"));
            } else {
                self.line(&format!("}} else if {test} {{"));
            }
            self.depth += 1;
            self.decision(sub, rests, class)?;
            self.depth -= 1;
        }
        // What is read when no test passes; nothing to write when it reads
        // nothing.
        let before = self.out.len();
        if !tests.is_empty() {
            self.line("} else {");
            self.depth += 1;
        }
        let mark = self.out.len();
        match default {
            Some(i) => {
                self.items(&rests[*i], class, false)?;
                if self.out.len() == mark && !tests.is_empty() {
                    self.out.truncate(before);
                    self.depth -= 1;
                    self.line("}");
                    return Ok(());
                }
            }
            // A reader that looks further ahead says what it expected
            // where the words stop fitting.
            None if *offset > 0 && reader(self.g).lookahead > LOOKAHEAD => {
                self.line(&format!("return Err(r.expected_at({offset}, {there:?}));"));
            }
            None if self.turns.len() > 1 => {
                let starts = starts_name("part");
                let one = format!("r.unexpected({expected:?}, {starts})?;");
                if 4 * self.depth + one.len() <= WIDTH && expected.len() < 30 {
                    self.line(&one);
                } else {
                    self.line("r.unexpected(");
                    self.line(&format!("    {expected:?},"));
                    self.line(&format!("    {starts},"));
                    self.line(")?;");
                }
            }
            None => {
                let call = format!("return Err(r.expected({expected:?}));");
                let inner = format!("r.expected({expected:?})");
                if 4 * self.depth + call.len() <= WIDTH {
                    self.line(&call);
                } else if 4 * (self.depth + 1) + inner.len() <= WIDTH {
                    self.line("return Err(");
                    self.depth += 1;
                    self.line(&inner);
                    self.depth -= 1;
                    self.line(");");
                } else {
                    self.line("return Err(r.expected(");
                    self.depth += 1;
                    self.line(&format!("{expected:?},"));
                    self.depth -= 1;
                    self.line("));");
                }
            }
        }
        if !tests.is_empty() {
            self.depth -= 1;
            self.line("}");
        }
        Ok(())
    }

    /// The parts of a class and how they are made into an object.
    fn parts(&mut self, class: &str) -> Result<(), String> {
        let p = self.class_parts(class)?;
        let order = p.order.clone();
        let fields = p.fields.clone();
        let kinds = p.kinds.clone();
        let article = if class.starts_with(['A', 'E', 'I', 'O', 'U']) {
            "an"
        } else {
            "a"
        };
        if let Some(kinds) = &kinds {
            self.line(&format!("/// The kinds of {article} {class}."));
            self.line("#[derive(Clone, Copy)]");
            self.line(&format!("pub(crate) enum {class}Kind {{"));
            self.depth += 1;
            for (kind, _) in kinds {
                self.line(&format!("{kind},"));
            }
            self.depth -= 1;
            self.line("}");
            self.line("");
        }
        self.line(&format!("/// The parts of {article} {class} read so far."));
        self.line("#[derive(Default)]");
        self.line(&format!("pub(crate) struct {class}Parts {{"));
        self.depth += 1;
        if kinds.is_some() {
            self.line(&format!("pub(crate) kind: Option<{class}Kind>,"));
        }
        for name in &order {
            let f = &fields[name];
            let ty = match f.shape {
                Shape::Many => format!("Vec<{}>", f.ty),
                _ => format!("Option<{}>", f.ty),
            };
            self.line(&format!("pub(crate) {}: {ty},", f.rust));
        }
        self.depth -= 1;
        self.line("}");
        self.line("");
        self.line(&format!("impl {class}Parts {{"));
        self.depth += 1;
        self.line(&format!("pub(crate) fn build(self) -> {class} {{"));
        self.depth += 1;
        let value = |name: &String| -> Result<String, String> {
            let f = &fields[name];
            Ok(match f.shape {
                Shape::Single if ["String", "i64", "bool"].contains(&f.ty.as_str()) => {
                    format!("{}: self.{}.unwrap_or_default()", f.rust, f.rust)
                }
                Shape::Single => format!("{}: self.{}.expect(\"{name} read\")", f.rust, f.rust),
                _ => format!("{}: self.{}", f.rust, f.rust),
            })
        };
        match &kinds {
            None => {
                let values: Vec<String> = order.iter().map(value).collect::<Result<_, _>>()?;
                self.object(class, &values, "");
            }
            Some(kinds) => {
                self.line("match self.kind {");
                self.depth += 1;
                for (kind, names) in kinds {
                    let values: Vec<String> = names.iter().map(value).collect::<Result<_, _>>()?;
                    let arm = format!("Some({class}Kind::{kind}) => ");
                    self.object(&format!("{class}::{kind}"), &values, &arm);
                }
                self.line("None => unreachable!(\"every alternative chooses a kind\"),");
                self.depth -= 1;
                self.line("}");
            }
        }
        self.depth -= 1;
        self.line("}");
        self.depth -= 1;
        self.line("}");
        Ok(())
    }

    /// An object made of its values, as rustfmt writes it.
    fn object(&mut self, path: &str, values: &[String], arm: &str) {
        let comma = if arm.is_empty() { "" } else { "," };
        let fields = values.join(", ");
        if values.is_empty() {
            self.line(&format!("{arm}{path}{comma}"));
        } else if fields.len() <= 18
            && 4 * self.depth + arm.len() + path.len() + fields.len() + 6 <= WIDTH
        {
            self.line(&format!("{arm}{path} {{ {fields} }}{comma}"));
        } else {
            self.line(&format!("{arm}{path} {{"));
            self.depth += 1;
            for v in values {
                self.line(&format!("{v},"));
            }
            self.depth -= 1;
            self.line(&format!("}}{comma}"));
        }
    }

    fn compile(mut self, source: &str, module: &str) -> Result<String, String> {
        let entry = self.g.start.clone();
        let class = self.class_of(&entry)?.to_string();
        let reader = reader(self.g).module;
        self.out = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The printing grammar `{}` read in reverse (step 56b): one function\n\
             //! per rule, deciding from the next words what the grammar wrote\n\
             //! (`crate::grammar::reading`), the words of its language read by the\n\
             //! language's own parser (`{reader}`).\n\n",
            self.g.name
        );
        self.line(&format!("use crate::{module}::*;"));
        self.line("use crate::tuml::Error;");
        self.line("use crate::tuml::lexer::Tok;");
        self.line(&format!("use {reader}::{{Reader, class}};"));
        self.line("");
        self.line(&format!("/// A {class} read as the grammar writes it."));
        self.line(&format!(
            "pub(crate) fn read(r: &mut Reader) -> Result<Option<{class}>, Error> {{"
        ));
        self.depth += 1;
        self.line("let at = r.begin();");
        self.line(&format!("let mut p = {class}Parts::default();"));
        self.line(&format!("r_{entry}(r, &mut p)?;"));
        self.line("r.made(p, at)");
        self.depth -= 1;
        self.line("}");
        let compiled = self.reading.compiled(&entry);
        let mut classes: Vec<String> = Vec::new();
        for r in self
            .g
            .rules
            .iter()
            .filter(|r| compiled.contains(&r.name.as_str()))
        {
            let c = r.returns.clone().unwrap_or_default();
            if !classes.contains(&c) {
                classes.push(c);
            }
        }
        for c in &classes {
            self.line("");
            self.parts(c)?;
        }
        let rules: Vec<(String, &Term, String)> = self
            .g
            .rules
            .iter()
            .filter(|r| compiled.contains(&r.name.as_str()))
            .map(|r| {
                (
                    r.name.clone(),
                    &r.body,
                    r.returns.clone().unwrap_or_default(),
                )
            })
            .collect();
        for (name, body, class) in rules {
            self.line("");
            let sig = format!(
                "fn r_{name}(r: &mut Reader, p: &mut {class}Parts) -> Result<(), Error> {{"
            );
            self.line(&sig);
            self.depth += 1;
            let last = name == entry;
            self.entry = last;
            self.term(body, &class, last)
                .map_err(|e| format!("rule {name}: {e}"))?;
            self.line("Ok(())");
            self.depth -= 1;
            self.line("}");
        }
        self.entry = false;
        self.object_functions(&entry)?;
        // A grammar without punctuation tests no token.
        if !self.out.contains("Tok::") {
            self.out = self.out.replacen("use crate::tuml::lexer::Tok;\n", "", 1);
        }
        Ok(self.out)
    }
}

/// The code that reads the word or punctuation `text`.
fn read_word(text: &str) -> String {
    match symbol(text) {
        Some(t) => format!("r.symbol(Tok::{t})?;"),
        None => format!("r.keyword({text:?})?;"),
    }
}

/// The constant of the words `rule` begins with.
fn starts_name(rule: &str) -> String {
    format!("{}_STARTS", rule.to_uppercase())
}

/// The Rust parser of `grammar`, which reads from its first rule objects
/// of the metamodel whose structure is `structure`.
pub fn compile(
    grammar: &PrintingGrammar,
    structure: &Structure,
    source: &str,
    module: &str,
) -> Result<String, CartridgeError> {
    let problems = qed_model::grammar::reading::check(grammar);
    if !problems.is_empty() {
        return Err(CartridgeError::Transformation(format!(
            "{}: {}",
            grammar.name,
            problems.join("; ")
        )));
    }
    Compiler::new(grammar, structure)
        .and_then(|c| c.compile(source, module))
        .map_err(|e| CartridgeError::Transformation(format!("{}: {e}", grammar.name)))
}

/// Patches read as `model/grammar/patch.print.ebnf` writes them, into
/// `model/self/patches.tuml`.
pub fn patches(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "patch.print",
        include_str!("../../../../model/grammar/patch.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &structure,
        "model/grammar/patch.print.ebnf",
        "patches",
    )
}

/// Transformations read as `model/grammar/transformation.print.ebnf`
/// writes them, into `model/self/transformation.tuml`: their head, derived
/// attributes, refusals, mappings, sources and items, the values and
/// conditions left to the transformation parser (`? parsed … ?`).
pub fn transformations(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "transformation.print",
        include_str!("../../../../model/grammar/transformation.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &structure,
        "model/grammar/transformation.print.ebnf",
        "transformation",
    )
}

/// Questions read as `model/grammar/question.print.ebnf` writes them, into
/// `model/self/questions.tuml`, their conditions left to the model's parser.
pub fn questions(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../model/grammar/question.print.ebnf");
    read_into(metamodel, "question.print", text, "questions")
}

/// Refusals, the answers that say no (step 63b), read as
/// `model/grammar/refusal.print.ebnf` writes them, into
/// `model/self/patches.tuml`.
pub fn refusals(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../model/grammar/refusal.print.ebnf");
    read_into(metamodel, "refusal.print", text, "patches")
}

/// Answers read back as `model/grammar/answer.print.ebnf` writes them, into
/// `model/self/answers.tuml`.
pub fn answers(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../model/grammar/answer.print.ebnf");
    read_into(metamodel, "answer.print", text, "answers")
}

/// A parser compiled from the grammar `text` of `model/grammar/NAME.ebnf`
/// into the metamodel `module` holds in Rust.
fn read_into(
    metamodel: &qed_model::ir::Model,
    name: &str,
    text: &str,
    module: &str,
) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(name, text)
        .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    let source = format!("model/grammar/{name}.ebnf");
    compile(&grammar, &structure, &source, module)
}
