//! The model's printing grammar compiled into a parser (step 56b):
//! `model/grammar/tuml.print.ebnf` read in reverse, one function per rule,
//! deciding from the next words what the grammar wrote, as
//! `qed_model::grammar::reading` decides. Unlike patches and
//! transformations, whose parsers fill the parts of their metamodel's
//! objects, a model is read straight into the syntax tree its resolver
//! reads: each class of words and each rule left to the model's parser is
//! a function of the reader (`qed_model::tuml::syntax::model_reading`) that
//! gives its value, the values of an object are kept in its parts, and the
//! reader makes the part of the tree they stand for.
//!
//! From the grammar come too:
//! - where a name of several words ends: what its rule reads after it, two
//!   words at most, with the phrases the grammar says end every name;
//! - what an error says it expected (`? expected a class name ?`);
//! - how reading goes on after an error: the items of a list, each after a
//!   `-`, recover at the next one, and a word left out before an article
//!   (`Rule "positive" a Pump:`) is reported and read on.

use std::collections::BTreeMap;
use std::fmt::Write;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_model::grammar::reading::{
    Atom, Decision, Reader, Reading, items, name_ends, reader, refs, symbol,
};
use qed_model::grammars::{AssignOperator, PrintingGrammar, Term};
use qed_model::tuml::syntax::RESERVED;
use qed_model::tuml::syntax::model_words::{NO_VALUE, PARSED};

/// The parts of the objects of a class: a field for each attribute read,
/// with its Rust type, and the kinds chosen by `#Kind`.
#[derive(Default)]
struct Parts {
    fields: Vec<(String, String)>,
    kinds: Vec<String>,
}

struct Compiler<'g> {
    g: &'g PrintingGrammar,
    reading: Reading<'g>,
    reader: Reader,
    parts: BTreeMap<String, Parts>,
    /// How often each rule is read into the object of the rule that names
    /// it: once, it is written there.
    shared: BTreeMap<String, usize>,
    /// The rules that read an object of their own.
    objects: Vec<String>,
    out: String,
    depth: usize,
    /// Whether the rule being compiled is the first one, and how many
    /// repetitions the term being compiled is in: the objects the first
    /// rule repeats recover after an error.
    entry: bool,
    turns: usize,
    /// The class of the object it reads.
    class: String,
    /// The words that tests found next, not read yet.
    found: Vec<String>,
    /// The functions that read what several kinds share.
    functions: String,
}

/// What the alternatives of a decision are.
enum Mode {
    /// Parts of the object being read.
    Fill,
    /// Kinds, each read by its rule, which gives the value of the decision.
    Kinds,
    /// What is left of kinds whose first words were read into the parts of
    /// the last one, in the fields named.
    Shared {
        rules: Vec<String>,
        fields: Vec<String>,
    },
}

/// `TUML_UPPER`, `attribute_type` as the name of a type: `TumlUpper`,
/// `AttributeType`.
fn alias(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let w = w.to_lowercase();
            w[..1].to_uppercase() + &w[1..]
        })
        .collect()
}

fn field(attribute: &str) -> String {
    rust_ident(&snake(attribute))
}

impl<'g> Compiler<'g> {
    fn line(&mut self, text: &str) {
        let pad = "    ".repeat(self.depth);
        let _ = writeln!(self.out, "{pad}{text}");
    }

    fn rule(&self, name: &str) -> Result<(&'g Term, String), String> {
        self.g
            .rules
            .iter()
            .find(|r| r.name == name)
            .and_then(|r| Some((&r.body, r.returns.clone()?)))
            .ok_or_else(|| format!("no rule {name} that returns a class"))
    }

    /// The kinds a rule chooses between, when each of its alternatives is
    /// a kind read by a rule of its own (`#Enumeration enumeration`): it
    /// gives what that rule gives.
    fn union(&self, name: &str) -> Result<bool, String> {
        let (body, class) = self.rule(name)?;
        let Term::Alternatives { options } = body else {
            return Ok(false);
        };
        for o in options {
            match items(o).as_slice() {
                [Term::Expectation { .. }] => {}
                [Term::Case { kind }, Term::RuleRef { rule }]
                    if *kind != class && self.rule(rule)?.1 == *kind => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    /// The Rust type of the object `rule` reads.
    fn object_type(&self, rule: &str) -> Result<String, String> {
        let class = self.rule(rule)?.1;
        Ok(if self.reading.is_parsed(rule) {
            format!("read::{}", alias(rule))
        } else if self.union(rule)? {
            format!("read::{class}")
        } else {
            format!("<{class}Parts as Made>::Object")
        })
    }

    fn add(&mut self, class: &str, name: String, ty: String) {
        let parts = self.parts.entry(class.to_string()).or_default();
        if !parts.fields.iter().any(|f| f.0 == name) {
            parts.fields.push((name, ty));
        }
    }

    /// Notes the fields and kinds that `t`, read into an object of
    /// `class`, fills.
    fn fields(&mut self, t: &Term, class: &str) -> Result<(), String> {
        match t {
            Term::Case { kind } => {
                let parts = self.parts.entry(class.to_string()).or_default();
                if !parts.kinds.contains(kind) {
                    parts.kinds.push(kind.clone());
                }
            }
            Term::Sequence { items: all } | Term::Alternatives { options: all } => {
                for x in all {
                    self.fields(x, class)?;
                }
            }
            Term::Optional { term } | Term::Repetition { term } => self.fields(term, class)?,
            Term::RuleRef { rule } if self.reading.is_parsed(rule) => {
                self.add(class, field(rule), format!("Option<read::{}>", alias(rule)));
            }
            Term::RuleRef { rule } => {
                *self.shared.entry(rule.clone()).or_default() += 1;
                let (_, of) = self.rule(rule)?;
                if of != class {
                    return Err(format!("{rule} reads a {of} into a {class}"));
                }
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => {
                let of = match &**term {
                    _ if *operator == AssignOperator::SetFlag => {
                        self.add(class, field(attribute), "bool".into());
                        return Ok(());
                    }
                    Term::Lexeme { class: c }
                        if self.reading.is_test(c) || NO_VALUE.contains(&c.as_str()) =>
                    {
                        return Ok(());
                    }
                    Term::Lexeme { class: c } => format!("read::{}", alias(c)),
                    Term::RuleRef { rule } => self.object_type(rule)?,
                    _ => return Err(format!("{attribute}: this term is not read yet")),
                };
                let ty = match operator {
                    AssignOperator::AddItem => format!("Vec<{of}>"),
                    _ => format!("Option<{of}>"),
                };
                self.add(class, field(attribute), ty);
            }
            _ => {}
        }
        Ok(())
    }

    /// Code that reads `items`, followed by `after` in their rule; `last`
    /// when they end the first rule.
    fn items(&mut self, items: &[&Term], after: &[Term], last: bool) -> Result<(), String> {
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
                _ => {}
            }
            let next = items[i..]
                .iter()
                .find(|t| !matches!(t, Term::Layout { .. } | Term::Expectation { .. }));
            // `"-" attributes+=attribute_line`: an item of a list, which
            // recovers after an error at the next one.
            if let (
                Term::Literal { text },
                Some(Term::Assignment {
                    attribute,
                    operator: AssignOperator::AddItem,
                    term,
                }),
            ) = (t, next)
                && text == "-"
            {
                i += 1;
                let read = match &**term {
                    Term::RuleRef { rule } => self.object_read(rule)?,
                    Term::Lexeme { class } => format!("Reader::{}", class.to_lowercase()),
                    _ => return Err(format!("{attribute}: this item is not read yet")),
                };
                if let Some(what) = called.take() {
                    self.line(&format!("r.dash_called({what:?})?;"));
                }
                self.found.clear();
                self.line(&format!("if let Some(v) = r.item({read})? {{"));
                self.line(&format!("    p.{}.push(v);", field(attribute)));
                self.line("}");
                continue;
            }
            let rest: Vec<Term> = items[i..]
                .iter()
                .map(|t| (*t).clone())
                .chain(after.iter().cloned())
                .collect();
            let article = matches!(
                next,
                Some(Term::Assignment { term, .. })
                    if matches!(&**term, Term::Lexeme { class } if class == "TUML_SMALL_ARTICLE")
            );
            match t {
                Term::Literal { text } => self.word_read(text, called, article),
                Term::Lexeme { class } if !self.reading.is_test(class) => {
                    let read = self.class_read(class, called, &rest)?;
                    self.line(&format!("{read}?;"));
                }
                Term::Assignment {
                    attribute,
                    operator,
                    term,
                } => self.assignment(attribute, operator, term, called, &rest)?,
                t => self.term(t, &rest, last && i > end)?,
            }
            called = None;
        }
        Ok(())
    }

    /// Code that reads the word or punctuation `text`: a word a test found
    /// there is only passed.
    fn word_read(&mut self, text: &str, called: Option<&str>, article: bool) {
        if self.found.first().is_some_and(|w| w == text) {
            self.found.remove(0);
            self.line("r.bump();");
            return;
        }
        self.found.clear();
        self.line(&match (symbol(text), called) {
            (Some(t), None) => format!("r.punct(Tok::{t})?;"),
            (Some(t), Some(what)) => format!("r.punct_called(Tok::{t}, {what:?})?;"),
            (None, Some(what)) => format!("r.word_called({text:?}, {what:?})?;"),
            // `for` left out before `a Pump`: reported and read on.
            (None, None) if article => format!("r.word_before_article({text:?})?;"),
            (None, None) => format!("r.word({text:?})?;"),
        });
    }

    fn term(&mut self, t: &Term, after: &[Term], last: bool) -> Result<(), String> {
        match t {
            Term::Case { kind } => {
                self.line(&format!("p.kind = Some({}Kind::{kind});", self.class));
            }
            Term::Sequence { items } => {
                let items: Vec<&Term> = items.iter().collect();
                self.items(&items, after, last)?;
            }
            Term::Alternatives { options } => {
                let choice = self.reading.choice(options)?;
                // What follows the common words is any of the rests.
                let rests = Term::Alternatives {
                    options: choice
                        .rests
                        .iter()
                        .map(|r| Term::Sequence {
                            items: r.iter().map(|t| (*t).clone()).collect(),
                        })
                        .collect(),
                };
                let then: Vec<Term> = std::iter::once(rests)
                    .chain(after.iter().cloned())
                    .collect();
                self.items(&choice.prefix, &then, false)?;
                self.found.clear();
                self.decision(&choice.decision, &choice.rests, after, &[], &Mode::Fill)?;
            }
            Term::Optional { term } => {
                self.found.clear();
                // `[ description=TUML_DESCRIPTION ]`.
                if let [
                    Term::Assignment {
                        attribute,
                        operator: AssignOperator::SetValue,
                        term,
                    },
                ] = items(term)
                    .into_iter()
                    .filter(|t| !matches!(t, Term::Layout { .. }))
                    .collect::<Vec<_>>()
                    .as_slice()
                    && matches!(&**term, Term::Lexeme { class } if class == "TUML_DESCRIPTION")
                {
                    self.line(&format!("p.{} = r.description();", field(attribute)));
                    return Ok(());
                }
                let starts = self.reading.starts(term)?;
                let mut test = self.begins(term, after)?;
                // `[ "for" article=TUML_SMALL_ARTICLE … ]`: `for` left out.
                let words = self.reading.sequences(&[term], 2)?;
                if let [Atom::Word(w)] = starts.as_slice()
                    && !words.is_empty()
                    && words
                        .iter()
                        .all(|s| matches!(s.get(1), Some(Atom::Word(a)) if a == "a" || a == "an"))
                {
                    test = format!("{test} || r.left_out({w:?})");
                    self.found.clear();
                }
                self.line(&format!("if {test} {{"));
                self.depth += 1;
                self.items(&items(term), after, false)?;
                self.depth -= 1;
                self.line("}");
                self.found.clear();
            }
            Term::Repetition { term } => {
                self.found.clear();
                let test = if last {
                    "!r.at_end()".to_string()
                } else {
                    self.begins(term, after)?
                };
                // A turn is followed by the next one, or by what follows.
                let again: Vec<Term> = std::iter::once(t.clone())
                    .chain(after.iter().cloned())
                    .collect();
                self.line(&format!("while {test} {{"));
                self.depth += 1;
                self.turns += 1;
                self.items(&items(term), &again, false)?;
                self.turns -= 1;
                self.depth -= 1;
                self.line("}");
                self.found.clear();
            }
            Term::RuleRef { rule } if self.reading.is_parsed(rule) => {
                self.found.clear();
                self.line(&format!("p.{} = Some(r.{rule}()?);", field(rule)));
            }
            // A rule read into this object, written here when only here.
            Term::RuleRef { rule }
                if self.shared.get(rule) == Some(&1) && !self.objects.contains(rule) =>
            {
                let body = self.rule(rule)?.0;
                self.items(&items(body), after, false)?;
            }
            Term::RuleRef { rule } => {
                self.found.clear();
                self.line(&format!("r_{rule}(r, p)?;"));
            }
            _ => {}
        }
        Ok(())
    }

    /// The test that `term`, an optional part or a turn of a repetition,
    /// begins here: by its first word or, when what follows it, `after`,
    /// may begin alike, by two. The words it finds are noted.
    fn begins(&mut self, term: &Term, after: &[Term]) -> Result<String, String> {
        let starts = self.reading.starts(term)?;
        let after: Vec<&Term> = after.iter().collect();
        let alike = self.reading.sequences(&after, 1)?.iter().any(|s| {
            s.first().is_some_and(|a| {
                starts.contains(a)
                    || matches!((a, starts.as_slice()), (Atom::Class(c), [Atom::Word(w)])
                        if c == "TUML_LOWER" && symbol(w).is_none() && !RESERVED.contains(&w.as_str()))
            })
        });
        self.found.clear();
        if !alike {
            if let [Atom::Word(w)] = starts.as_slice() {
                self.found.push(w.clone());
            }
            return self.tests(0, &starts);
        }
        let called = self.called(term, 0);
        let both: Vec<&Term> = std::iter::once(term).chain(after).collect();
        let mut tests = Vec::new();
        for s in self.reading.sequences(&both, 2)? {
            // Only what begins with the part itself.
            if !starts.contains(&s[0]) {
                continue;
            }
            let test = s
                .iter()
                .enumerate()
                .map(|(k, a)| match (a, &called) {
                    (Atom::Class(c), Some(what))
                        if k == 1 && ["TUML_UPPER", "TUML_LOWER"].contains(&c.as_str()) =>
                    {
                        Ok(format!("r.starts_called(1, class::{c}, {what:?})"))
                    }
                    _ => self.test(k, a),
                })
                .collect::<Result<Vec<_>, _>>()?
                .join(" && ");
            if !tests.contains(&test) {
                tests.push(test);
            }
            if let Atom::Word(w) = &s[0]
                && self.found.is_empty()
            {
                self.found.push(w.clone());
                if let (1, Some(Atom::Word(w))) = (starts.len(), s.get(1)) {
                    self.found.push(w.clone());
                }
            }
        }
        if tests.len() > 1 {
            self.found.clear();
        }
        Ok(tests.join(" || "))
    }

    /// What the first part of `t` that the grammar names is called.
    fn called(&self, t: &Term, depth: usize) -> Option<String> {
        match t {
            Term::Expectation { what } => Some(what.clone()),
            Term::RuleRef { rule } if depth < 8 && !self.reading.is_parsed(rule) => {
                self.called(self.rule(rule).ok()?.0, depth + 1)
            }
            t => t.children().into_iter().find_map(|x| self.called(x, depth)),
        }
    }

    /// The call that reads a word of `class`, a name with where it ends.
    fn class_read(
        &mut self,
        class: &str,
        called: Option<&str>,
        after: &[Term],
    ) -> Result<String, String> {
        self.found.clear();
        let method = class.to_lowercase();
        if !self.reader.names.contains(&class) {
            return Ok(match called {
                Some(what) => format!("r.{method}({what:?})"),
                None => format!("r.{method}()"),
            });
        }
        let what = called.ok_or_else(|| {
            format!("say what the name {class} is, before it: ? expected a class name ?")
        })?;
        let after: Vec<&Term> = after.iter().collect();
        let mut follow: Vec<String> = Vec::new();
        for s in self.reading.sequences(&after, 2)? {
            // Punctuation and the end of the rule end a name already.
            match s.first() {
                None => continue,
                Some(Atom::Word(w)) if symbol(w).is_some() => continue,
                Some(Atom::Class(c)) if self.reader.names.contains(&c.as_str()) => {
                    return Err(format!(
                        "{what}: a name is followed by another name ({c}), so it cannot end"
                    ));
                }
                _ => {}
            }
            let phrase = self.phrase(&s);
            if !follow.contains(&phrase) {
                follow.push(phrase);
            }
        }
        Ok(format!(
            "r.{method}({what:?}, NAME_ENDS, &[{}])",
            follow.join(", ")
        ))
    }

    /// A phrase of atoms as the reader tests it.
    fn phrase(&self, atoms: &[Atom]) -> String {
        let parts: Vec<String> = atoms
            .iter()
            .map(|a| match a {
                Atom::Word(w) => format!("End::Word({w:?})"),
                Atom::Class(c) if self.reader.ahead.contains(&c.as_str()) => {
                    format!("End::Class(class::{c})")
                }
                Atom::Class(_) => "End::Any".to_string(),
            })
            .collect();
        format!("&[{}]", parts.join(", "))
    }

    /// The function that reads an object with `rule`.
    fn object_read(&self, rule: &str) -> Result<String, String> {
        Ok(if self.reading.is_parsed(rule) {
            format!("Reader::{rule}")
        } else {
            format!("read_{rule}")
        })
    }

    fn assignment(
        &mut self,
        attribute: &str,
        operator: &AssignOperator,
        term: &Term,
        called: Option<&str>,
        after: &[Term],
    ) -> Result<(), String> {
        let to = field(attribute);
        let read = match (operator, term) {
            (_, Term::Lexeme { class }) if self.reading.is_test(class) => return Ok(()),
            (AssignOperator::SetFlag, t) => {
                for w in items(t) {
                    if let Term::Literal { text } = w {
                        self.word_read(text, None, false);
                    }
                }
                self.line(&format!("p.{to} = true;"));
                return Ok(());
            }
            (_, Term::Lexeme { class }) => {
                let read = self.class_read(class, called, after)?;
                if NO_VALUE.contains(&class.as_str()) {
                    self.line(&format!("{read}?;"));
                    return Ok(());
                }
                format!("{read}?")
            }
            (_, Term::RuleRef { rule }) => {
                self.found.clear();
                let read = self.object_read(rule)?;
                if self.entry && self.turns > 0 {
                    self.line(&format!("if let Some(v) = r.resume({read})? {{"));
                    self.line(&format!("    p.{to}.push(v);"));
                    self.line("}");
                    return Ok(());
                }
                format!("{read}(r)?")
            }
            _ => return Err(format!("{attribute}: this term is not read yet")),
        };
        self.line(&match operator {
            AssignOperator::AddItem => format!("p.{to}.push({read});"),
            _ => format!("p.{to} = Some({read});"),
        });
        Ok(())
    }

    fn tests(&self, offset: usize, atoms: &[Atom]) -> Result<String, String> {
        atoms
            .iter()
            .map(|a| self.test(offset, a))
            .collect::<Result<Vec<_>, _>>()
            .map(|t| t.join(" || "))
    }

    fn test(&self, offset: usize, a: &Atom) -> Result<String, String> {
        Ok(match (offset, a) {
            (0, Atom::Word(w)) => match symbol(w) {
                Some(t) => format!("r.at(&Tok::{t})"),
                None => format!("r.is_word({w:?})"),
            },
            (k, Atom::Word(w)) => match symbol(w) {
                Some(t) => format!("r.at_ahead({k}, &Tok::{t})"),
                None => format!("r.is_word_at({k}, {w:?})"),
            },
            (0, Atom::Class(c)) if self.reading.is_parsed(c) => format!("r.begins_{c}()"),
            (k, Atom::Class(c)) if k == 0 || self.reader.ahead.contains(&c.as_str()) => {
                format!("r.starts({k}, class::{c})")
            }
            (_, Atom::Class(c)) => {
                return Err(format!("the class {c} is tested past the next word"));
            }
        })
    }

    /// Code that decides between `rests`, the words `found` told already.
    fn decision(
        &mut self,
        d: &Decision,
        rests: &[Vec<&Term>],
        after: &[Term],
        found: &[String],
        mode: &Mode,
    ) -> Result<(), String> {
        let read = |me: &mut Self, i: usize| -> Result<(), String> {
            me.found = found.to_vec();
            match mode {
                Mode::Fill => {
                    me.items(&rests[i], after, false)?;
                    me.found.clear();
                    return Ok(());
                }
                Mode::Shared { rules, fields } => {
                    me.found.clear();
                    if i + 1 < rests.len() {
                        let class = me.rule(&rules[i])?.1;
                        let taken: Vec<String> = fields
                            .iter()
                            .map(|f| format!("{f}: std::mem::take(&mut p.{f})"))
                            .collect();
                        me.line(&format!(
                            "let mut parts = {class}Parts {{ {}, ..Default::default() }};",
                            taken.join(", ")
                        ));
                        me.line("let p = &mut parts;");
                    }
                    me.items(&rests[i], after, false)?;
                    me.line("parts.made(r, at)");
                    return Ok(());
                }
                Mode::Kinds => {}
            }
            let Some(Term::RuleRef { rule }) = rests[i].last() else {
                return Err("a kind is read by a rule of its own".into());
            };
            let read = if me.reading.is_parsed(rule) {
                format!("r.{rule}()")
            } else {
                format!("read_{rule}(r)")
            };
            me.line(&read);
            Ok(())
        };
        if let Decision::Shared {
            prefix,
            rests: left,
            then,
        } = d
        {
            return self.shared(prefix, left, then, rests, after, mode);
        }
        let Decision::Test {
            offset,
            tests,
            default,
            expected,
            there,
        } = d
        else {
            let Decision::Take(i) = d else { unreachable!() };
            return read(self, *i);
        };
        // Past the first words of a kind, the last of the kinds they begin
        // says what was expected.
        let fill = matches!(mode, Mode::Fill);
        let last = || tests.iter().filter_map(|t| taken(&t.1)).max();
        let default = match default {
            None if matches!(mode, Mode::Shared { .. }) || *offset > 0 && !fill => last(),
            d => *d,
        };
        // Kinds read when no other begins need no test.
        let tests: Vec<_> = tests
            .iter()
            .filter(|t| fill || !matches!(t.1, Decision::Take(i) if Some(i) == default))
            .collect();
        for (n, (atoms, sub)) in tests.iter().enumerate() {
            let test = self.tests(*offset, atoms)?;
            if n == 0 {
                self.line(&format!("if {test} {{"));
            } else {
                self.line(&format!("}} else if {test} {{"));
            }
            self.depth += 1;
            let mut found = found.to_vec();
            if let [Atom::Word(w)] = atoms.as_slice()
                && found.len() == *offset
            {
                found.push(w.clone());
            }
            self.decision(sub, rests, after, &found, mode)?;
            self.depth -= 1;
        }
        let before = self.out.len();
        if !tests.is_empty() {
            self.line("} else {");
            self.depth += 1;
        }
        let mark = self.out.len();
        match default {
            Some(i) => {
                read(self, i)?;
                if self.out.len() == mark && !tests.is_empty() {
                    self.out.truncate(before);
                    self.depth -= 1;
                    self.line("}");
                    return Ok(());
                }
            }
            None => {
                let error = if *offset == 0 {
                    format!("Err(r.error_value({expected:?}))")
                } else {
                    format!("Err(r.error_ahead({offset}, {there:?}))")
                };
                self.line(&if fill {
                    format!("return {error};")
                } else {
                    error
                });
            }
        }
        if !tests.is_empty() {
            self.depth -= 1;
            self.line("}");
        }
        Ok(())
    }

    /// Code that reads what alternatives share, then decides between what
    /// is left of them, `left`. Kinds that share their first words are read
    /// by a function of their own.
    fn shared(
        &mut self,
        prefix: &[Term],
        left: &[(usize, Vec<Term>)],
        then: &Decision,
        rests: &[Vec<&Term>],
        after: &[Term],
        mode: &Mode,
    ) -> Result<(), String> {
        let left_refs: Vec<Vec<&Term>> = left.iter().map(|l| l.1.iter().collect()).collect();
        if matches!(mode, Mode::Fill) {
            self.found.clear();
            let any = Term::Alternatives {
                options: left
                    .iter()
                    .map(|l| Term::Sequence { items: l.1.clone() })
                    .collect(),
            };
            let then_after: Vec<Term> = std::iter::once(any).chain(after.iter().cloned()).collect();
            self.items(&prefix.iter().collect::<Vec<_>>(), &then_after, false)?;
            self.found.clear();
            return self.decision(then, &left_refs, after, &[], mode);
        }
        let mut rules = Vec::new();
        for (i, _) in left {
            let Some(Term::RuleRef { rule }) = rests[*i].last() else {
                return Err("a kind is read by a rule of its own".into());
            };
            rules.push(rule.clone());
        }
        let name = format!("read_{}", rules.join("_or_"));
        self.line(&format!("{name}(r)"));
        if self.functions.contains(&format!("fn {name}(")) {
            return Ok(());
        }
        // The function, after the rules.
        let out = std::mem::take(&mut self.out);
        let depth = std::mem::replace(&mut self.depth, 0);
        let last = self.rule(rules.last().expect("kinds that share words"))?.1;
        self.class.clone_from(&last);
        self.line("");
        self.line(&format!(
            "/// A {} once it is read what they begin with alike.",
            rules.join(" or a ").replace('_', " ")
        ));
        self.line(&format!(
            "fn {name}(r: &mut Reader) -> Result<<{last}Parts as Made>::Object, Error> {{"
        ));
        self.depth += 1;
        self.line("let at = r.pos();");
        self.line(&format!("let mut parts = {last}Parts::default();"));
        self.line("let p = &mut parts;");
        self.items(&prefix.iter().collect::<Vec<_>>(), &[], false)?;
        let mut fields = Vec::new();
        for t in prefix {
            kept(t, &mut fields);
        }
        self.decision(then, &left_refs, &[], &[], &Mode::Shared { rules, fields })?;
        self.depth -= 1;
        self.line("}");
        let function = std::mem::replace(&mut self.out, out);
        self.depth = depth;
        self.functions.push_str(&function);
        Ok(())
    }

    /// The parts of `class`, as they are read.
    fn parts(&mut self, class: &str) {
        let parts = self.parts.remove(class).unwrap_or_default();
        self.line("");
        if !parts.kinds.is_empty() {
            self.line(&format!("/// The kinds of {class} read."));
            self.line("#[derive(Clone, Copy)]");
            self.line(&format!("pub(crate) enum {class}Kind {{"));
            for k in &parts.kinds {
                self.line(&format!("    {k},"));
            }
            self.line("}");
            self.line("");
        }
        self.line(&format!("/// What is read of a part {class}."));
        self.line("#[derive(Default)]");
        self.line(&format!("pub(crate) struct {class}Parts {{"));
        if !parts.kinds.is_empty() {
            self.line(&format!("    pub(crate) kind: Option<{class}Kind>,"));
        }
        for (name, ty) in &parts.fields {
            self.line(&format!("    pub(crate) {name}: {ty},"));
        }
        self.line("}");
    }

    fn compile(mut self, source: &str) -> Result<String, String> {
        let entry = self.g.start.clone();
        let module = self.reader.module;
        self.out = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The printing grammar `{}` read in reverse (step 56b): one function\n\
             //! per rule, deciding from the next words what the grammar wrote\n\
             //! (`crate::grammar::reading`). The values read are kept in the parts of\n\
             //! their object, which the reader (`{module}`)\n\
             //! makes into the syntax tree; it reads the classes of words and the\n\
             //! rules the grammar leaves to the model's parser too.\n\n",
            self.g.name
        );
        self.line("use crate::tuml::Error;");
        self.line("use crate::tuml::lexer::Tok;");
        self.line(&format!(
            "use {module}::{{End, Made, Reader, class, read}};"
        ));
        self.line("");
        self.line("/// The phrases before which every name ends.");
        let ends: Vec<String> = name_ends(self.g).iter().map(|e| self.phrase(e)).collect();
        self.line(&format!(
            "const NAME_ENDS: &[&[End]] = &[{}];",
            ends.join(", ")
        ));
        let compiled = self.reading.compiled(&entry);
        let mut classes: Vec<String> = Vec::new();
        self.objects.push(entry.clone());
        for name in &compiled {
            let (body, class) = self.rule(name)?;
            let mut used = Vec::new();
            assigned(body, &mut used);
            if self.union(name)? {
                refs(body, &mut used);
            } else {
                self.fields(body, &class)
                    .map_err(|e| format!("rule {name}: {e}"))?;
                if !classes.contains(&class) {
                    classes.push(class);
                }
            }
            self.objects.extend(used.into_iter().map(String::from));
        }
        for c in &classes {
            self.parts(c);
        }
        // What kinds that begin alike read after it is written twice.
        for name in &compiled {
            if self.union(name)?
                && let Term::Alternatives { options } = self.rule(name)?.0
            {
                let mut used = Vec::new();
                left_of_shared(&self.reading.choice(options)?.decision, &mut used);
                for rule in used {
                    *self.shared.entry(rule).or_default() += 1;
                }
            }
        }
        for name in compiled {
            let (body, class) = self.rule(name)?;
            let object = self.objects.iter().any(|o| o == name);
            let into = self.shared.get(name).copied().unwrap_or(0);
            if self.union(name)? {
                self.line("");
                self.line(&format!(
                    "pub(crate) fn read_{name}(r: &mut Reader) -> Result<read::{class}, Error> {{"
                ));
                self.depth += 1;
                let Term::Alternatives { options } = body else {
                    unreachable!("a choice of kinds")
                };
                let choice = self
                    .reading
                    .choice(options)
                    .map_err(|e| format!("rule {name}: {e}"))?;
                self.decision(&choice.decision, &choice.rests, &[], &[], &Mode::Kinds)?;
                self.depth -= 1;
                self.line("}");
                continue;
            }
            self.entry = name == entry;
            self.class.clone_from(&class);
            let error = |e: String| format!("rule {name}: {e}");
            if into > 1 || object && into > 0 {
                self.line("");
                self.line(&format!(
                    "fn r_{name}(r: &mut Reader, p: &mut {class}Parts) -> Result<(), Error> {{"
                ));
                self.depth += 1;
                self.items(&items(body), &[], self.entry).map_err(error)?;
                self.line("Ok(())");
                self.depth -= 1;
                self.line("}");
            }
            if object {
                self.line("");
                self.line(&format!(
                    "pub(crate) fn read_{name}(r: &mut Reader) -> Result<<{class}Parts as Made>::Object, Error> {{"
                ));
                self.depth += 1;
                self.line("let at = r.pos();");
                self.line(&format!("let mut parts = {class}Parts::default();"));
                if into > 0 {
                    self.line(&format!("r_{name}(r, &mut parts)?;"));
                } else {
                    self.line("let p = &mut parts;");
                    self.items(&items(body), &[], self.entry).map_err(error)?;
                }
                self.line("parts.made(r, at)");
                self.depth -= 1;
                self.line("}");
            }
        }
        let functions = std::mem::take(&mut self.functions);
        self.out.push_str(&functions);
        // The words the objects of the first rule begin with.
        let body = self.rule(&entry)?.0;
        for (rule, words) in self.repeated(body)? {
            self.line("");
            self.line(&format!("/// The words a {rule} begins with."));
            self.line(&format!(
                "pub(crate) const {}_STARTS: &[&str] = &{words:?};",
                rule.to_uppercase()
            ));
        }
        Ok(self.out)
    }

    /// The rules the first rule repeats, with the words each begins with.
    fn repeated(&self, body: &Term) -> Result<Vec<(String, Vec<String>)>, String> {
        let mut out = Vec::new();
        for t in items(body) {
            if let Term::Repetition { term } = t {
                let mut rules = Vec::new();
                assigned(term, &mut rules);
                for rule in rules {
                    let words = self.reading.starts(&Term::RuleRef { rule: rule.into() })?;
                    let words = words.into_iter().filter_map(|a| match a {
                        Atom::Word(w) => Some(w),
                        Atom::Class(_) => None,
                    });
                    out.push((rule.to_string(), words.collect()));
                }
            }
        }
        Ok(out)
    }
}

/// The fields `t` keeps a value in.
fn kept(t: &Term, out: &mut Vec<String>) {
    match t {
        Term::Assignment { term, .. } if matches!(&**term, Term::Lexeme { class } if NO_VALUE.contains(&class.as_str())) =>
            {}
        Term::Assignment { attribute, .. } => {
            let f = field(attribute);
            if !out.contains(&f) {
                out.push(f);
            }
        }
        t => t.children().into_iter().for_each(|x| kept(x, out)),
    }
}

/// The last alternative a decision takes.
fn taken(d: &Decision) -> Option<usize> {
    match d {
        Decision::Take(i) => Some(*i),
        Decision::Test { tests, default, .. } => tests
            .iter()
            .filter_map(|t| taken(&t.1))
            .chain(*default)
            .max(),
        Decision::Shared { rests, .. } => rests.iter().map(|r| r.0).max(),
    }
}

/// The rules read into an object after what kinds share.
fn left_of_shared(d: &Decision, out: &mut Vec<String>) {
    match d {
        Decision::Take(_) => {}
        Decision::Test { tests, .. } => tests.iter().for_each(|t| left_of_shared(&t.1, out)),
        Decision::Shared { rests, .. } => {
            for t in rests.iter().flat_map(|r| &r.1) {
                if let Term::RuleRef { rule } = t
                    && !out.contains(rule)
                {
                    out.push(rule.clone());
                }
            }
        }
    }
}

/// The rules `t` reads an attribute's value with.
fn assigned<'t>(t: &'t Term, out: &mut Vec<&'t str>) {
    match t {
        Term::Assignment { term, .. } => {
            if let Term::RuleRef { rule } = &**term {
                out.push(rule);
            }
        }
        t => t.children().into_iter().for_each(|x| assigned(x, out)),
    }
}

/// Models read as `model/grammar/tuml.print.ebnf` writes them, into the
/// syntax tree the model's resolver reads.
pub fn models() -> Result<String, CartridgeError> {
    let g = qed_model::grammar::printing::parse_ebnf(
        "tuml.print",
        include_str!("../../../../model/grammar/tuml.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let problems = qed_model::grammar::reading::check(&g);
    if !problems.is_empty() {
        return Err(CartridgeError::Transformation(format!(
            "tuml.print: {}",
            problems.join("; ")
        )));
    }
    if let Some(p) = g.parsed.iter().find(|p| !PARSED.contains(&p.as_str())) {
        return Err(CartridgeError::Transformation(format!(
            "tuml.print: the model's parser reads no rule {p}"
        )));
    }
    Compiler {
        g: &g,
        reading: Reading::new(&g),
        reader: reader(&g),
        parts: BTreeMap::new(),
        shared: BTreeMap::new(),
        objects: Vec::new(),
        out: String::new(),
        depth: 0,
        entry: false,
        turns: 0,
        class: String::new(),
        found: Vec::new(),
        functions: String::new(),
    }
    .compile("model/grammar/tuml.print.ebnf")
    .map_err(|e| CartridgeError::Transformation(format!("tuml.print: {e}")))
}
