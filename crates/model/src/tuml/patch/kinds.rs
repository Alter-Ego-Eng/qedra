//! The names and kinds of top-level declarations, as patches name them.

use super::super::syntax::Decl;

/// The top-level name of a declaration, for enumerations, classes and associations.
pub(super) fn top_name(d: &Decl) -> Option<&str> {
    match d {
        Decl::Enum { name, .. }
        | Decl::Class { name, .. }
        | Decl::Association { name, .. }
        | Decl::Format { name, .. } => Some(&name.text),
        _ => None,
    }
}

pub(super) fn kind(d: &Decl) -> &'static str {
    match d {
        Decl::Enum { .. } => "an enumeration",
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
    }
}
