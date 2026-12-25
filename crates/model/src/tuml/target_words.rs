//! Target models in words: the phrases that stand for statuses, language
//! facts, constructs, idioms, kinds of values and rewrites, shared by the
//! parser, the printer and the exported grammar.

use crate::target::{
    Absence, Construct, ErrorStyle, Idiom, LanguageFact, Outcome, Overflow, Rewrite, Typing,
    ValueKind,
};

/// The meanings of statuses, in words.
pub(super) const OUTCOMES: [(Outcome, &str); 6] = [
    (Outcome::Ok, "ok"),
    (Outcome::InvalidArgument, "invalid argument"),
    (Outcome::OutOfRange, "out of range"),
    (Outcome::NotAllowed, "not allowed"),
    (Outcome::Refused, "refused"),
    (Outcome::RuleBroken, "rule broken"),
];

pub(super) const TYPINGS: [(Typing, &str); 2] =
    [(Typing::Static, "static"), (Typing::Dynamic, "dynamic")];

pub(super) const ABSENCES: [(Absence, &str); 4] = [
    (Absence::NoAbsence, "no value is absent"),
    (Absence::NullPointers, "pointers may be null"),
    (Absence::OptionalTypes, "absent values have optional types"),
    (Absence::NullEverywhere, "any value may be null"),
];

pub(super) const OVERFLOWS: [(Overflow, &str); 5] = [
    (Overflow::Wraps, "wraps"),
    (Overflow::Undefined, "is undefined"),
    (Overflow::Traps, "traps"),
    (Overflow::Saturates, "saturates"),
    (Overflow::Impossible, "cannot happen"),
];

pub(super) const ERRORS: [(ErrorStyle, &str); 4] = [
    (ErrorStyle::StatusCodes, "status codes"),
    (ErrorStyle::ResultTypes, "result types"),
    (ErrorStyle::Exceptions, "exceptions"),
    (ErrorStyle::Panics, "panics"),
];

/// Every language fact, with its sentence, in canonical order.
pub fn facts() -> Vec<(LanguageFact, String)> {
    let none = LanguageFact {
        typing: None,
        absence: None,
        unsigned_overflow: None,
        signed_overflow: None,
        errors: None,
        description: None,
    };
    let mut all = Vec::new();
    for (t, w) in TYPINGS {
        all.push((
            LanguageFact {
                typing: Some(t),
                ..none.clone()
            },
            format!("typing is {w}"),
        ));
    }
    for (a, w) in ABSENCES {
        all.push((
            LanguageFact {
                absence: Some(a),
                ..none.clone()
            },
            w.to_string(),
        ));
    }
    for (o, w) in OVERFLOWS {
        all.push((
            LanguageFact {
                unsigned_overflow: Some(o.clone()),
                ..none.clone()
            },
            format!("unsigned overflow {w}"),
        ));
    }
    for (o, w) in OVERFLOWS {
        all.push((
            LanguageFact {
                signed_overflow: Some(o),
                ..none.clone()
            },
            format!("signed overflow {w}"),
        ));
    }
    for (e, w) in ERRORS {
        all.push((
            LanguageFact {
                errors: Some(e),
                ..none.clone()
            },
            format!("errors are {w}"),
        ));
    }
    all
}

/// What a fact is about (`typing`, `unsigned overflow`); `none` when it sets
/// nothing.
pub fn fact_key(f: &LanguageFact) -> &'static str {
    match f {
        LanguageFact {
            typing: Some(_), ..
        } => "typing",
        LanguageFact {
            absence: Some(_), ..
        } => "absence",
        LanguageFact {
            unsigned_overflow: Some(_),
            ..
        } => "unsigned overflow",
        LanguageFact {
            signed_overflow: Some(_),
            ..
        } => "signed overflow",
        LanguageFact {
            errors: Some(_), ..
        } => "errors",
        _ => "none",
    }
}

/// A fact's sentence, as target models write it.
pub fn fact_words(f: &LanguageFact) -> String {
    let bare = LanguageFact {
        description: None,
        ..f.clone()
    };
    facts()
        .into_iter()
        .find(|(x, _)| *x == bare)
        .map_or_else(String::new, |(_, w)| w)
}

/// The constructs a target may refuse, in words.
pub const CONSTRUCTS: [(Construct, &str); 17] = [
    (Construct::UnrangedInteger, "an integer without a range"),
    (Construct::WideRange, "a range wider than 32 bits"),
    (
        Construct::MissingInitialValue,
        "a value without an initial value",
    ),
    (Construct::Decimal, "a decimal"),
    (Construct::Text, "text"),
    (Construct::Identifier, "an identifier"),
    (Construct::Reference, "a reference to an object"),
    (Construct::OptionalValue, "an optional value"),
    (Construct::SeveralValues, "several values"),
    (Construct::UnboundedList, "a list without a maximum"),
    (Construct::Bridge, "a call to an operation"),
    (Construct::Association, "an association"),
    (Construct::Hierarchy, "a class hierarchy"),
    (Construct::Recursion, "a recursive operation"),
    (Construct::Rounds, "a value computed in rounds"),
    (Construct::Time, "a moment or a date"),
    (Construct::ContainedObject, "a contained object"),
];

/// The idioms a language may have, in words.
pub const IDIOMS: [(Idiom, &str); 5] = [
    (Idiom::CompoundAssignments, "compound assignments"),
    (Idiom::NamedConstants, "named constants"),
    (Idiom::IteratorQuantifiers, "quantifiers as iterators"),
    (Idiom::IteratorSums, "sums as iterators"),
    (Idiom::Selections, "choices as selections"),
];

/// An idiom in words, as target models write it.
pub fn idiom_words(i: &Idiom) -> &'static str {
    IDIOMS.iter().find(|(x, _)| x == i).map_or("", |(_, w)| w)
}

/// The kinds of values whose types a target model spells, in words.
pub const VALUES: [(ValueKind, &str); 10] = [
    (ValueKind::TruthValues, "truth values"),
    (ValueKind::Integers, "integers"),
    (ValueKind::Decimals, "decimals"),
    (ValueKind::Texts, "text"),
    (ValueKind::Identifiers, "identifiers"),
    (ValueKind::Moments, "moments"),
    (ValueKind::Dates, "dates"),
    (ValueKind::OptionalValues, "optional values"),
    (ValueKind::Lists, "lists"),
    (ValueKind::OwnKind, "values of their own kind"),
];

/// A kind of value in words, as target models write it.
pub fn value_words(k: &ValueKind) -> &'static str {
    VALUES.iter().find(|(x, _)| x == k).map_or("", |(_, w)| w)
}

/// Whether values of the kind hold another value, whose type `{}` stands
/// for in the spelling.
pub fn holds_a_value(k: &ValueKind) -> bool {
    matches!(
        k,
        ValueKind::OptionalValues | ValueKind::Lists | ValueKind::OwnKind
    )
}

/// The rewrites a target may need, in words.
pub(super) const REWRITES: [(Rewrite, &str); 2] = [
    (Rewrite::UnrolledLists, "lists unrolled"),
    (Rewrite::QuantifiersAsLoops, "quantifiers as loops"),
];

/// A rewrite in words, as target models write it.
pub fn rewrite_words(r: &Rewrite) -> &'static str {
    REWRITES.iter().find(|(x, _)| x == r).map_or("", |(_, w)| w)
}

/// A construct in words, as target models write it.
pub fn construct_words(c: &Construct) -> &'static str {
    CONSTRUCTS
        .iter()
        .find(|(x, _)| x == c)
        .map_or("", |(_, w)| w)
}

pub(super) fn outcome_words(o: &Outcome) -> &'static str {
    OUTCOMES.iter().find(|(x, _)| x == o).map_or("", |(_, w)| w)
}
