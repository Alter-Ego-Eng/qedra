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
use qed_model::grammar::reading::{Atom, Decision, Reading, items};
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
/// with their fields.
struct Parts {
    fields: BTreeMap<String, Part>,
    order: Vec<String>,
    kinds: Option<Vec<(String, Vec<String>)>>,
}

struct Compiler<'g> {
    g: &'g PrintingGrammar,
    reading: Reading<'g>,
    rules: BTreeMap<&'g str, (&'g Term, String)>,
    parts: BTreeMap<String, Parts>,
    out: String,
    depth: usize,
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
        let mut parts = BTreeMap::new();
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
            if r.union {
                let mut kinds = Vec::new();
                for v in &r.variants {
                    for f in &v.fields {
                        add(&mut p, f)?;
                    }
                    kinds.push((
                        v.name.clone(),
                        v.fields.iter().map(|f| f.name.clone()).collect(),
                    ));
                }
                p.kinds = Some(kinds);
            } else {
                for f in &r.fields {
                    add(&mut p, f)?;
                }
            }
            parts.insert(r.name.clone(), p);
        }
        Ok(Compiler {
            g,
            reading: Reading::new(g),
            rules,
            parts,
            out: String::new(),
            depth: 0,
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

    fn part(&self, class: &str, attribute: &str) -> Result<Part, String> {
        self.parts
            .get(class)
            .and_then(|p| p.fields.get(attribute))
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
        for (i, t) in items.iter().enumerate() {
            self.term(t, class, last && i == end)?;
        }
        Ok(())
    }

    fn term(&mut self, t: &Term, class: &str, last: bool) -> Result<(), String> {
        match t {
            Term::Layout { .. } => {}
            Term::Literal { text } => self.line(&format!("r.keyword({text:?})?;")),
            Term::Case { kind } => {
                if self.parts.get(class).is_none_or(|p| p.kinds.is_none()) {
                    return Err(format!("#{kind} chooses a kind of {class}, which has none"));
                }
                self.line(&format!("p.kind = Some({class}Kind::{kind});"));
            }
            Term::Lexeme { class: c } if c == "END" || c == "ABSENT" => {}
            Term::Lexeme { class: c } => self.line(&format!("r.word(class::{c})?;")),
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
                self.items(&items(term), class, false)?;
                self.depth -= 1;
                self.line("}");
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
        if matches!(term, Term::Lexeme { class } if class == "END" || class == "ABSENT") {
            return Ok(());
        }
        let part = self.part(class, attribute)?;
        let set = |v: &str| match operator {
            AssignOperator::AddItem => format!("p.{}.push({v});", part.rust),
            _ => format!("p.{} = Some({v});", part.rust),
        };
        match (operator, term) {
            (AssignOperator::SetFlag, _) => {
                return Err(format!("{attribute}: a flag is not read yet"));
            }
            (_, Term::Lexeme { class: c }) => {
                let read = if part.ty == "i64" {
                    format!("r.number(class::{c})?")
                } else {
                    format!("r.word(class::{c})?")
                };
                self.line(&set(&read));
            }
            (_, Term::Literal { text }) => {
                self.line(&format!("r.keyword({text:?})?;"));
                self.line(&set(&format!("{text:?}.to_string()")));
            }
            (_, Term::RuleRef { rule }) => {
                let of = self.class_of(rule)?.to_string();
                if of != part.ty {
                    return Err(format!(
                        "{attribute} holds a {}, {rule} reads a {of}",
                        part.ty
                    ));
                }
                self.line("let at = r.begin();");
                self.line(&format!("let mut q = {of}Parts::default();"));
                self.line(&format!("r_{rule}(r, &mut q)?;"));
                self.line("let v = q.build();");
                self.line("r.made(&v, at)?;");
                self.line(&set("v"));
            }
            _ => return Err(format!("{attribute}: this term is not read yet")),
        }
        Ok(())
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
            (0, Atom::Word(w)) => format!("r.is({w:?})"),
            (k, Atom::Word(w)) => format!("r.is_at({k}, {w:?})"),
            (0, Atom::Class(c)) => format!("r.starts(class::{c})"),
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
        } = d
        else {
            let Decision::Take(i) = d else { unreachable!() };
            return self.items(&rests[*i], class, false);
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
        let p = self
            .parts
            .get(class)
            .ok_or_else(|| format!("no class {class}"))?;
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
            self.line(&format!("enum {class}Kind {{"));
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
        self.line(&format!("struct {class}Parts {{"));
        self.depth += 1;
        if kinds.is_some() {
            self.line(&format!("kind: Option<{class}Kind>,"));
        }
        for name in &order {
            let f = &fields[name];
            let ty = match f.shape {
                Shape::Many => format!("Vec<{}>", f.ty),
                _ => format!("Option<{}>", f.ty),
            };
            self.line(&format!("{}: {ty},", f.rust));
        }
        self.depth -= 1;
        self.line("}");
        self.line("");
        self.line(&format!("impl {class}Parts {{"));
        self.depth += 1;
        self.line(&format!("fn build(self) -> {class} {{"));
        self.depth += 1;
        let value = |name: &String| -> Result<String, String> {
            let f = &fields[name];
            Ok(match f.shape {
                Shape::Single if ["String", "i64", "bool"].contains(&f.ty.as_str()) => {
                    format!("{}: self.{}.unwrap_or_default()", f.rust, f.rust)
                }
                Shape::Single => return Err(format!("{name} holds one {}, not read yet", f.ty)),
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
        self.out = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The printing grammar `{}` read in reverse (step 56b): one function\n\
             //! per rule, deciding from the next words what the grammar wrote\n\
             //! (`crate::grammar::reading`), the words of the model language read\n\
             //! by the model's own parser (`crate::tuml::syntax::reading`).\n\n",
            self.g.name
        );
        self.line(&format!("use crate::{module}::*;"));
        self.line("use crate::tuml::Error;");
        self.line("use crate::tuml::syntax::reading::{Reader, class};");
        self.line("");
        self.line(&format!("/// A {class} read as the grammar writes it."));
        self.line(&format!(
            "pub(crate) fn read(r: &mut Reader) -> Result<{class}, Error> {{"
        ));
        self.depth += 1;
        self.line("let at = r.begin();");
        self.line(&format!("let mut p = {class}Parts::default();"));
        self.line(&format!("r_{entry}(r, &mut p)?;"));
        self.line("let v = p.build();");
        self.line("r.made(&v, at)?;");
        self.line("Ok(v)");
        self.depth -= 1;
        self.line("}");
        let mut classes: Vec<String> = Vec::new();
        for r in &self.g.rules {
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
            self.term(body, &class, last)
                .map_err(|e| format!("rule {name}: {e}"))?;
            self.line("Ok(())");
            self.depth -= 1;
            self.line("}");
        }
        Ok(self.out)
    }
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
