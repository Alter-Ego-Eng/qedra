//! The model's printing grammar compiled into a parser (step 56b):
//! `model/grammar/tuml.print.ebnf` read in reverse, one function per rule,
//! deciding from the next words what the grammar wrote, as
//! `qed_model::grammar::reading` decides. Unlike patches and
//! transformations, whose parsers fill the parts of their metamodel's
//! objects, a model is read into the syntax tree its resolver reads: the
//! compiled parser hands each attribute's value to the reader
//! (`qed_model::tuml::syntax::model_reading`), which makes the objects.
//!
//! Each name of several words is given its follow: what its rule reads
//! after it, two words at most, from the grammar; with the phrases the
//! grammar says end every name (`? names end before … ?`), that is where
//! the name ends.

use std::fmt::Write;

use qed_cartridge_api::CartridgeError;
use qed_model::grammar::reading::{Atom, Decision, Reading, items, name_ends, reader, symbol};
use qed_model::grammars::{AssignOperator, PrintingGrammar, Term};

struct Compiler<'g> {
    g: &'g PrintingGrammar,
    reading: Reading<'g>,
    /// The classes read as names, and those testable past the next word.
    names: &'static [&'static str],
    ahead: &'static [&'static str],
    out: String,
    depth: usize,
    /// Whether the rule being compiled is the first one, and how many
    /// repetitions the term being compiled is in: the objects the first
    /// rule repeats recover after an error.
    entry: bool,
    turns: usize,
}

impl<'g> Compiler<'g> {
    fn line(&mut self, text: &str) {
        let pad = "    ".repeat(self.depth);
        let _ = writeln!(self.out, "{pad}{text}");
    }

    fn class_of(&self, rule: &str) -> Result<String, String> {
        self.g
            .rules
            .iter()
            .find(|r| r.name == rule)
            .and_then(|r| r.returns.clone())
            .ok_or_else(|| format!("no rule {rule} that returns a class"))
    }

    /// Code that reads `items`, followed by `after` in their rule; `last`
    /// when they end the first rule.
    fn items(&mut self, items: &[&Term], after: &[Term], last: bool) -> Result<(), String> {
        let end = items
            .iter()
            .rposition(|t| !matches!(t, Term::Layout { .. }))
            .unwrap_or(0);
        for (i, t) in items.iter().enumerate() {
            let rest: Vec<Term> = items[i + 1..]
                .iter()
                .map(|t| (*t).clone())
                .chain(after.iter().cloned())
                .collect();
            self.term(t, &rest, last && i == end)?;
        }
        Ok(())
    }

    fn term(&mut self, t: &Term, after: &[Term], last: bool) -> Result<(), String> {
        match t {
            Term::Layout { .. } => {}
            Term::Literal { text } => self.line(&read_word(text)),
            Term::Case { kind } => self.line(&format!("r.kind(p, {kind:?});")),
            Term::Lexeme { class } if self.reading.is_test(class) => {}
            Term::Lexeme { class } => self.word(class, "", after)?,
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
                self.decision(&choice.decision, &choice.rests, after)?;
            }
            Term::Optional { term } => {
                let test = self.tests(&self.reading.starts(term)?)?;
                self.line(&format!("if {test} {{"));
                self.depth += 1;
                self.items(&items(term), after, false)?;
                self.depth -= 1;
                self.line("}");
            }
            Term::Repetition { term } => {
                let test = if last {
                    "!r.at_end()".to_string()
                } else {
                    self.tests(&self.reading.starts(term)?)?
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
            }
            Term::RuleRef { rule } if self.reading.is_parsed(rule) => {
                self.line(&format!(
                    "r.parsed(parsed::{}, p, \"\")?;",
                    rule.to_uppercase()
                ));
            }
            Term::RuleRef { rule } => self.line(&format!("r_{rule}(r, p)?;")),
            Term::Assignment {
                attribute,
                operator,
                term,
            } => self.assignment(attribute, operator, term, after)?,
        }
        Ok(())
    }

    /// Code that reads a word of `class` into `attribute`; a name is given
    /// where it ends.
    fn word(&mut self, class: &str, attribute: &str, after: &[Term]) -> Result<(), String> {
        if !self.names.contains(&class) {
            self.line(&format!("r.word(class::{class}, p, {attribute:?})?;"));
            return Ok(());
        }
        let after: Vec<&Term> = after.iter().collect();
        let mut follow: Vec<String> = Vec::new();
        for s in self.reading.sequences(&after, 2)? {
            // Punctuation and the end of the rule end a name already.
            match s.first() {
                None => continue,
                Some(Atom::Word(w)) if symbol(w).is_some() => continue,
                Some(Atom::Class(c)) if self.names.contains(&c.as_str()) => {
                    return Err(format!(
                        "{attribute}: a name is followed by another name ({c}), so it cannot end"
                    ));
                }
                _ => {}
            }
            let phrase = self.phrase(&s);
            if !follow.contains(&phrase) {
                follow.push(phrase);
            }
        }
        let call = format!(
            "r.name(class::{class}, NAME_ENDS, &[{}], p, {attribute:?})?;",
            follow.join(", ")
        );
        self.line(&call);
        Ok(())
    }

    /// A phrase of atoms as the reader tests it.
    fn phrase(&self, atoms: &[Atom]) -> String {
        let parts: Vec<String> = atoms
            .iter()
            .map(|a| match a {
                Atom::Word(w) => format!("End::Word({w:?})"),
                Atom::Class(c) if self.ahead.contains(&c.as_str()) => {
                    format!("End::Class(class::{c})")
                }
                Atom::Class(_) => "End::Any".to_string(),
            })
            .collect();
        format!("&[{}]", parts.join(", "))
    }

    fn assignment(
        &mut self,
        attribute: &str,
        operator: &AssignOperator,
        term: &Term,
        after: &[Term],
    ) -> Result<(), String> {
        match (operator, term) {
            (_, Term::Lexeme { class }) if self.reading.is_test(class) => {}
            (AssignOperator::SetFlag, t) => {
                for w in items(t) {
                    if let Term::Literal { text } = w {
                        self.line(&read_word(text));
                    }
                }
                self.line(&format!("p.flag({attribute:?});"));
            }
            (_, Term::Lexeme { class }) => self.word(class, attribute, after)?,
            (_, Term::RuleRef { rule }) if self.reading.is_parsed(rule) => {
                self.line(&format!(
                    "r.parsed(parsed::{}, p, {attribute:?})?;",
                    rule.to_uppercase()
                ));
            }
            (_, Term::RuleRef { rule }) => {
                let class = self.class_of(rule)?;
                let call = if self.entry && self.turns > 0 {
                    format!("r.resume(&[], {class:?}, p, {attribute:?}, r_{rule})?;")
                } else {
                    format!("r.object({class:?}, p, {attribute:?}, r_{rule})?;")
                };
                self.line(&call);
            }
            _ => return Err(format!("{attribute}: this term is not read yet")),
        }
        Ok(())
    }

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
            (_, Atom::Word(w)) if symbol(w).is_some() => {
                return Err(format!("the punctuation {w} is tested past the next word"));
            }
            (k, Atom::Word(w)) => format!("r.is_at({k}, {w:?})"),
            (0, Atom::Class(c)) if self.reading.is_parsed(c) => {
                format!("r.begins(parsed::{})", c.to_uppercase())
            }
            (0, Atom::Class(c)) => format!("r.starts(class::{c})"),
            (k, Atom::Class(c)) if self.ahead.contains(&c.as_str()) => {
                format!("r.starts_at({k}, class::{c})")
            }
            (_, Atom::Class(c)) => {
                return Err(format!("the class {c} is tested past the next word"));
            }
        })
    }

    fn decision(
        &mut self,
        d: &Decision,
        rests: &[Vec<&Term>],
        after: &[Term],
    ) -> Result<(), String> {
        let Decision::Test {
            offset,
            tests,
            default,
            expected,
        } = d
        else {
            let Decision::Take(i) = d else { unreachable!() };
            return self.items(&rests[*i], after, false);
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
            self.decision(sub, rests, after)?;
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
                self.items(&rests[*i], after, false)?;
                if self.out.len() == mark && !tests.is_empty() {
                    self.out.truncate(before);
                    self.depth -= 1;
                    self.line("}");
                    return Ok(());
                }
            }
            None => self.line(&format!("return Err(r.expected({expected:?}));")),
        }
        if !tests.is_empty() {
            self.depth -= 1;
            self.line("}");
        }
        Ok(())
    }

    fn compile(mut self, source: &str) -> Result<String, String> {
        let entry = self.g.start.clone();
        let module = reader(self.g).module;
        self.out = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The printing grammar `{}` read in reverse (step 56b): one function\n\
             //! per rule, deciding from the next words what the grammar wrote\n\
             //! (`crate::grammar::reading`), each attribute's value handed to the\n\
             //! reader (`{module}`), which makes the objects and reads\n\
             //! the rules the grammar leaves to the model's parser.\n\n",
            self.g.name
        );
        self.line("use crate::tuml::Error;");
        self.line("use crate::tuml::lexer::Tok;");
        self.line(&format!(
            "use {module}::{{End, Object, Reader, class, parsed}};"
        ));
        self.line("");
        self.line("/// The phrases before which every name ends.");
        let ends: Vec<String> = name_ends(self.g).iter().map(|e| self.phrase(e)).collect();
        self.line(&format!(
            "const NAME_ENDS: &[&[End]] = &[{}];",
            ends.join(", ")
        ));
        self.line("");
        self.line(&format!(
            "/// A {} read as the grammar writes it.",
            self.class_of(&entry)?
        ));
        self.line("pub(crate) fn read(r: &mut Reader) -> Result<Object, Error> {");
        self.depth += 1;
        self.line("let mut p = Object::new();");
        self.line(&format!("r_{entry}(r, &mut p)?;"));
        self.line("Ok(p)");
        self.depth -= 1;
        self.line("}");
        let compiled = self.reading.compiled(&entry);
        let rules: Vec<(String, Term)> = self
            .g
            .rules
            .iter()
            .filter(|r| compiled.contains(&r.name.as_str()))
            .map(|r| (r.name.clone(), r.body.clone()))
            .collect();
        for (name, body) in rules {
            self.line("");
            self.line(&format!(
                "fn r_{name}(r: &mut Reader, p: &mut Object) -> Result<(), Error> {{"
            ));
            self.depth += 1;
            self.entry = name == entry;
            self.term(&body, &[], self.entry)
                .map_err(|e| format!("rule {name}: {e}"))?;
            self.line("Ok(())");
            self.depth -= 1;
            self.line("}");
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
    let known = qed_model::tuml::syntax::model_reading::PARSED;
    if let Some(p) = g.parsed.iter().find(|p| !known.contains(&p.as_str())) {
        return Err(CartridgeError::Transformation(format!(
            "tuml.print: the model's parser reads no rule {p}"
        )));
    }
    let r = reader(&g);
    Compiler {
        g: &g,
        reading: Reading::new(&g),
        names: r.names,
        ahead: r.ahead,
        out: String::new(),
        depth: 0,
        entry: false,
        turns: 0,
    }
    .compile("model/grammar/tuml.print.ebnf")
    .map_err(|e| CartridgeError::Transformation(format!("tuml.print: {e}")))
}
