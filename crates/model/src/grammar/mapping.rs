//! The check of a printing grammar's mapping against its metamodel (step
//! 54b): every rule prints a class or enumeration of the metamodel, every
//! assignment names an attribute of the class it prints, with the operator
//! its multiplicity and type call for, and the rule or class of words it
//! uses prints the attribute's type. Kinds and values that no alternative
//! prints are reported as warnings: the printer refuses such an object.

use std::collections::BTreeSet;

use crate::grammars::{AssignOperator, PrintingGrammar, Term};
use crate::ir::{Attribute, Model, PrimType, TypeRef};

/// A finding on a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: String,
    pub message: String,
    /// An error fails the check; a warning says what cannot be printed.
    pub error: bool,
}

/// The findings of `g`'s mapping to the metamodel `m`, in rule order.
/// The word classes that print a whole object rather than a value: the
/// part of `are distinct` that qed's language writes from its path.
const OBJECT_WORDS: &[&str] = &["TUML_COLLECTED"];

pub fn check(g: &PrintingGrammar, m: &Model) -> Vec<Finding> {
    let c = Checker { g, m };
    let mut out = Vec::new();
    for r in &g.rules {
        let Some(owner) = &r.returns else {
            out.push(c.error(&r.name, "says nothing it prints: write `returns CLASS`"));
            continue;
        };
        if !c.is_class(owner) && !c.is_enum(owner) {
            out.push(c.error(
                &r.name,
                &format!(
                    "prints {owner}, which is no class or enumeration of {}",
                    m.name
                ),
            ));
            continue;
        }
        if !c.fragment(&r.name) {
            c.walk(&r.name, &r.body, owner, &mut out);
        }
        c.coverage(&r.name, &r.body, owner, &mut out);
    }
    // A grammar that is also read (step 56b): its classes have readers,
    // and the next two words decide each choice.
    if super::reading::is_read(g) {
        for e in super::reading::check(g) {
            let (rule, message) = e.split_once(": ").unwrap_or(("", &e));
            out.push(c.error(rule, &format!("read: {message}")));
        }
    }
    out
}

struct Checker<'a> {
    g: &'a PrintingGrammar,
    m: &'a Model,
}

impl Checker<'_> {
    fn error(&self, rule: &str, message: &str) -> Finding {
        Finding {
            rule: rule.to_string(),
            message: message.to_string(),
            error: true,
        }
    }

    fn is_class(&self, n: &str) -> bool {
        self.m.classes.iter().any(|c| c.name == n)
    }

    fn is_enum(&self, n: &str) -> bool {
        self.m.enums.iter().any(|e| e.name == n)
    }

    fn superclass(&self, n: &str) -> Option<&str> {
        self.m
            .classes
            .iter()
            .find(|c| c.name == n)
            .and_then(|c| c.superclass.as_deref())
    }

    /// `n` or one of the classes it is a kind of.
    fn ancestors(&self, n: &str) -> Vec<String> {
        let mut out = vec![n.to_string()];
        while let Some(s) = self.superclass(out.last().unwrap()) {
            out.push(s.to_string());
        }
        out
    }

    fn attribute(&self, class: &str, name: &str) -> Option<&Attribute> {
        self.ancestors(class).into_iter().find_map(|c| {
            self.m
                .classes
                .iter()
                .find(|k| k.name == c)?
                .attrs
                .iter()
                .find(|a| a.name == name)
        })
    }

    /// The kinds of an abstract class, or the values of an enumeration.
    fn cases(&self, owner: &str) -> Vec<String> {
        if let Some(e) = self.m.enums.iter().find(|e| e.name == owner) {
            return e.literals.iter().map(|l| l.name.clone()).collect();
        }
        self.m
            .classes
            .iter()
            .filter(|k| k.superclass.as_deref() == Some(owner))
            .map(|k| k.name.clone())
            .collect()
    }

    /// Whether `kind` is a kind of the class `owner`, through others too, or a
    /// value of the enumeration.
    fn is_case(&self, owner: &str, kind: &str) -> bool {
        self.cases(owner).iter().any(|c| c == kind)
            || (kind != owner && self.ancestors(kind).iter().any(|a| a == owner))
    }

    fn body(&self, rule: &str) -> Option<&Term> {
        self.g
            .rules
            .iter()
            .find(|r| r.name == rule)
            .map(|r| &r.body)
    }

    /// A rule that prints an abstract class without choosing a kind: a part
    /// shared by several kinds, checked where each calls it.
    fn fragment(&self, rule: &str) -> bool {
        let abstract_class = |n: &str| self.m.classes.iter().any(|c| c.name == n && c.r#abstract);
        self.returns(rule).is_some_and(abstract_class)
            && self.body(rule).is_some_and(|b| !has_case(b))
    }

    fn returns(&self, rule: &str) -> Option<&str> {
        self.g
            .rules
            .iter()
            .find(|r| r.name == rule)
            .and_then(|r| r.returns.as_deref())
    }

    /// Checks `t`, printed for an object of `class` (or the kind a `#Kind`
    /// before it in a sequence chose).
    fn walk(&self, rule: &str, t: &Term, class: &str, out: &mut Vec<Finding>) {
        match t {
            Term::Literal { .. }
            | Term::Lexeme { .. }
            | Term::Layout { .. }
            | Term::Expectation { .. } => {}
            Term::Case { kind } => {
                if !self.is_case(class, kind) {
                    out.push(self.error(rule, &format!("#{kind} is no kind or value of {class}")));
                }
            }
            Term::RuleRef { rule: called } => match self.returns(called) {
                Some(r) if !self.ancestors(class).iter().any(|a| a == r) => {
                    out.push(self.error(
                        rule,
                        &format!(
                            "{called} prints a {r}, not this {class}: assign it to an attribute"
                        ),
                    ));
                }
                // A fragment shared by kinds (`arguments`): checked for the
                // kind that calls it.
                Some(r) if r != class && self.fragment(called) => {
                    if let Some(body) = self.body(called) {
                        self.walk(called, body, class, out);
                    }
                }
                _ => {}
            },
            Term::Sequence { items } => {
                let mut current = class.to_string();
                for x in items {
                    self.walk(rule, x, &current, out);
                    if let Term::Case { kind } = x
                        && self.is_class(kind)
                        && self.is_case(class, kind)
                    {
                        current = kind.clone();
                    }
                }
            }
            Term::Alternatives { options } => {
                options.iter().for_each(|x| self.walk(rule, x, class, out))
            }
            Term::Optional { term } | Term::Repetition { term } => {
                self.walk(rule, term, class, out)
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => self.assignment(rule, class, attribute, operator, term, out),
        }
    }

    fn assignment(
        &self,
        rule: &str,
        class: &str,
        attribute: &str,
        operator: &AssignOperator,
        term: &Term,
        out: &mut Vec<Finding>,
    ) {
        let Some(a) = self.attribute(class, attribute) else {
            out.push(self.error(rule, &format!("a {class} has no attribute {attribute}")));
            return;
        };
        let many = a.multiplicity.upper.is_none();
        let flag = matches!(
            a.r#type,
            TypeRef::PrimTypeRef {
                prim: PrimType::Bool
            }
        ) && !many;
        let fits = match operator {
            AssignOperator::AddItem => many,
            AssignOperator::SetFlag => flag,
            AssignOperator::SetValue => !many,
        };
        if !fits {
            let what = if many {
                "a list: write +="
            } else if flag {
                "a truth value: write ?= or ="
            } else {
                "one value: write ="
            };
            out.push(self.error(rule, &format!("{class}.{attribute} is {what}")));
        }
        if *operator == AssignOperator::SetFlag {
            return;
        }
        let target = match &a.r#type {
            TypeRef::ClassTypeRef { target } | TypeRef::EnumTypeRef { target } => {
                Some(target.as_str())
            }
            TypeRef::PrimTypeRef { .. } => None,
        };
        let ok = match (term, target) {
            (Term::Lexeme { .. }, None) => true,
            // A word assigned: the value it is written for (step 56b).
            (Term::Literal { .. }, None) => true,
            // Tests that print nothing, of any type: an attribute with no
            // value, a list with no item left (step 56a).
            (Term::Lexeme { class }, _) if class == "ABSENT" || class == "END" => true,
            // A reference holds an id, a text: a word prints it.
            (Term::Lexeme { .. }, Some(_)) if a.kind == crate::ir::AttrKind::Ref => true,
            // A word class that reads a whole object (step 56a).
            (Term::Lexeme { class }, Some(_)) if OBJECT_WORDS.contains(&class.as_str()) => true,
            (Term::Case { kind }, Some(t)) => self.is_case(t, kind),
            // A rule that prints the type, or one of its kinds (`activity
            // returns Operation` for a list of Member).
            (Term::RuleRef { rule: r }, Some(t)) => self
                .returns(r)
                .is_some_and(|x| self.ancestors(x).iter().any(|a| a == t)),
            (Term::Alternatives { options }, _) => options.iter().all(|o| {
                matches!(o, Term::Literal { .. } | Term::Lexeme { .. }) == target.is_none()
            }),
            _ => false,
        };
        if !ok {
            let ty = target.unwrap_or("a value");
            out.push(self.error(
                rule,
                &format!("{class}.{attribute} holds {ty}, which this term does not print"),
            ));
        }
    }

    /// Warns of the kinds or values of `owner` that `body` never prints.
    fn coverage(&self, rule: &str, body: &Term, owner: &str, out: &mut Vec<Finding>) {
        fn found(t: &Term, top: &mut BTreeSet<String>, by: &mut Vec<(String, String)>) {
            match t {
                Term::Case { kind } => {
                    top.insert(kind.clone());
                }
                Term::Assignment {
                    attribute, term, ..
                } => {
                    if let Term::Case { kind } = term.as_ref() {
                        by.push((attribute.clone(), kind.clone()));
                    }
                }
                Term::Sequence { items } => items.iter().for_each(|x| found(x, top, by)),
                Term::Alternatives { options } => options.iter().for_each(|x| found(x, top, by)),
                Term::Optional { term } | Term::Repetition { term } => found(term, top, by),
                _ => {}
            }
        }
        let (mut top, mut by) = (BTreeSet::new(), Vec::new());
        found(body, &mut top, &mut by);
        // The kinds and values every rule printing the same class or
        // enumeration chooses (layers of expressions, operators split by
        // precedence): checked once, at the first of those rules.
        let printing: Vec<_> = self
            .g
            .rules
            .iter()
            .filter(|r| r.returns.as_deref().unwrap_or(&r.name) == owner)
            .collect();
        let first = printing.first().is_none_or(|r| r.name == rule);
        let mut all = BTreeSet::new();
        for r in &printing {
            found(&r.body, &mut all, &mut Vec::new());
        }
        if first && (!top.is_empty() || self.is_enum(owner)) {
            let top = &all;
            for k in self.cases(owner) {
                // A kind printed by a rule of its own (`if_clause returns
                // IfClause`), where it is written, is covered there.
                let own_rule = self
                    .g
                    .rules
                    .iter()
                    .any(|r| r.returns.as_deref() == Some(&k));
                if !top.contains(&k) && !own_rule {
                    out.push(Finding {
                        rule: rule.to_string(),
                        message: format!("no alternative prints {owner} {k}"),
                        error: false,
                    });
                }
            }
        }
        let attributes: BTreeSet<&String> = by.iter().map(|(a, _)| a).collect();
        for a in attributes {
            let Some(TypeRef::EnumTypeRef { target }) = self.attribute(owner, a).map(|x| &x.r#type)
            else {
                continue;
            };
            for v in self.cases(target) {
                if !by.iter().any(|(x, k)| x == a && *k == v) {
                    out.push(Finding {
                        rule: rule.to_string(),
                        message: format!("no alternative prints a {owner} whose {a} is {v}"),
                        error: false,
                    });
                }
            }
        }
    }
}

/// Whether `t` chooses a kind or value (`#Kind`) outside an assignment.
fn has_case(t: &Term) -> bool {
    match t {
        Term::Case { .. } => true,
        Term::Sequence { items } => items.iter().any(has_case),
        Term::Alternatives { options } => options.iter().any(has_case),
        Term::Optional { term } | Term::Repetition { term } => has_case(term),
        _ => false,
    }
}
