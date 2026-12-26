//! The names and kinds of top-level declarations, as patches name them.

use super::super::syntax::{Decl, Document};

/// The top-level name of a declaration, for enumerations, classes and associations.
pub(super) fn top_name(d: &Decl) -> Option<&str> {
    match d {
        Decl::Enum { name, .. }
        | Decl::Class { name, .. }
        | Decl::Association { name, .. }
        | Decl::Format { name, .. } => Some(&name.text),
        Decl::Actor(a) => Some(&a.name.text),
        _ => None,
    }
}

pub(super) fn kind(d: &Decl) -> &'static str {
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
