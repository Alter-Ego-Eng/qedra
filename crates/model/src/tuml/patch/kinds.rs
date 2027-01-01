//! The names and kinds of top-level declarations, as patches name them.

use super::super::lexer::Pos;
use super::super::syntax::{Decl, Document};

/// The top-level name of a declaration, for enumerations, classes and associations.
pub(crate) fn top_name(d: &Decl) -> Option<&str> {
    match d {
        Decl::Enum { name, .. }
        | Decl::Class { name, .. }
        | Decl::Association { name, .. }
        | Decl::Format { name, .. } => Some(&name.text),
        Decl::Actor(a) => Some(&a.name.text),
        _ => None,
    }
}

pub(crate) fn kind(d: &Decl) -> &'static str {
    match d {
        Decl::Enum { .. } => "an enumeration",
        Decl::TextMaximum { .. } => "the most characters of a text",
        Decl::Format { .. } => "a text format",
        Decl::Class { .. } => "a class",
        Decl::Association { .. } => "an association",
        Decl::Rule { .. } => "a rule",
        Decl::StateMachine { .. } => "a state machine",
        Decl::Operation { .. } => "an operation",
        Decl::Query(_) => "a query",
        Decl::Requirement(_) => "a requirement",
        Decl::Scenario(_) => "a scenario",
        Decl::Examples(_) => "examples",
        Decl::Derived { .. } => "a derived value",
        Decl::Code { .. } => "an element defined in code",
        Decl::Instance(_) => "an instance",
        Decl::Preference(_) => "a preference",
        Decl::Actor(_) => "an actor",
        Decl::Right(_) => "a right",
    }
}

/// The element defined in code that `d` makes precise, if any: a class or an
/// enumeration for a type, an operation for an operation, of the same name.
pub(super) fn code_decl_for(doc: &Document, d: &Decl) -> Option<usize> {
    use super::super::resolve::code_id;
    use super::super::syntax::CodeDeclKind;
    let (kind, id) = match d {
        Decl::Class { name, .. } | Decl::Enum { name, .. } => {
            (CodeDeclKind::Type, name.text.clone())
        }
        Decl::Operation { name, .. } => (
            CodeDeclKind::Operation,
            super::super::names::camel(&name.words),
        ),
        _ => return None,
    };
    doc.decls.iter().position(|e| match e {
        Decl::Code {
            kind: k,
            name,
            quoted,
            ..
        } if *k == kind => {
            let code = if *quoted || kind == CodeDeclKind::Type {
                name.clone()
            } else {
                name.replace(' ', "_")
            };
            code_id(kind, &code) == id
        }
        _ => false,
    })
}

pub(super) fn same_code(a: &Decl, b: &Decl) -> bool {
    matches!((a, b), (Decl::Code { kind: k1, name: n1, .. }, Decl::Code { kind: k2, name: n2, .. }) if k1 == k2 && n1 == n2)
}

/// The declaration of `doc` that `d` adds to, replaces or changes.
pub(crate) fn written_as(doc: &Document, d: &Decl) -> Option<usize> {
    let key = super::super::cut::key(d);
    let same = |e: &Decl| match (e, d) {
        (Decl::StateMachine { context: a, .. }, Decl::StateMachine { context: b, .. }) => {
            a.text == b.text
        }
        _ => match (top_name(e), top_name(d)) {
            (Some(a), Some(b)) => a == b,
            _ => super::super::cut::key(e) == key,
        },
    };
    doc.decls
        .iter()
        .position(same)
        .or_else(|| code_decl_for(doc, d))
}

/// Whether a declaration goes with the class of that name when it is
/// removed: its rules, its state machine, its derived values, queries and
/// scenarios.
pub(crate) fn belongs_to(d: &Decl, class: &str) -> bool {
    match d {
        Decl::Rule { context, .. }
        | Decl::StateMachine { context, .. }
        | Decl::Derived { context, .. } => context.text == class,
        Decl::Scenario(s) => s.context.text == class,
        Decl::Query(q) => [&q.selects, &q.context]
            .into_iter()
            .flatten()
            .any(|c| c.text == class),
        _ => false,
    }
}

/// Where a declaration names what it declares.
pub(crate) fn position(d: &Decl) -> Pos {
    match d {
        Decl::Enum { name, .. }
        | Decl::Class { name, .. }
        | Decl::Association { name, .. }
        | Decl::Format { name, .. }
        | Decl::StateMachine { name, .. } => name.pos,
        Decl::Rule { name_pos, .. } => *name_pos,
        Decl::Derived { name, .. } | Decl::Operation { name, .. } => name.pos,
        Decl::TextMaximum { pos, .. } | Decl::Code { pos, .. } => *pos,
        Decl::Query(q) => q.name.pos,
        Decl::Requirement(r) => r.name_pos,
        Decl::Scenario(s) => s.name_pos,
        Decl::Examples(x) => x.of.pos(),
        Decl::Instance(i) => i.name.pos,
        Decl::Preference(p) => p.name_pos,
        Decl::Actor(a) => a.name.pos,
        Decl::Right(r) => r.actor.pos,
    }
}
