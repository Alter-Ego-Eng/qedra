//! The model and patch grammar as data, exported for grammar-constrained
//! decoding: EBNF (people, prompts), GBNF (llama.cpp and compatible engines)
//! and Lark (Earley parsers and hosted CFG decoding).
//!
//! The exported grammars accept a superset of what the Rust parser accepts
//! (spacing is free, and two context rules of the parser are not expressed):
//! they prevent malformed output, the parser stays normative.
//!
//! With a vocabulary (a model), the positions that must name existing elements
//! (what a patch removes or replaces, and the model name and version) only
//! accept the model's names: an LLM cannot invent a target.

use crate::ir::Model;
use crate::language::{Grammar, Language, Role, Word};
use crate::tuml::names::{last_segment, words};

mod common;
mod conditions;
use common::*;

mod bnf;
pub mod certificates;
mod closed;
mod exports;
pub mod lookahead;
pub mod lr1;
pub mod mapping;
pub mod printing;
pub mod push;
pub mod recognize;
pub mod unparse;

mod vocabulary;
pub use bnf::{Analysis, analyse, bnf};
pub use exports::*;
use vocabulary::vocabulary_rules;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum G {
    /// A keyword or punctuation, written as is.
    Lit(String),
    /// Another rule, or a terminal (UPPER, LOWER, NUMBER, STRING).
    Ref(&'static str),
    Seq(Vec<G>),
    Alt(Vec<G>),
    Opt(Box<G>),
    /// Zero or more.
    Star(Box<G>),
}

fn lit(s: &str) -> G {
    G::Lit(s.to_string())
}
fn r(name: &'static str) -> G {
    G::Ref(name)
}
fn opt(g: G) -> G {
    G::Opt(Box::new(g))
}
fn star(g: G) -> G {
    G::Star(Box::new(g))
}
/// One or more.
fn plus(g: G) -> G {
    G::Seq(vec![g.clone(), star(g)])
}
/// A sequence of words and punctuation from a phrase: `"is one of :"`.
fn words_of(phrase: &str) -> Vec<G> {
    phrase.split(' ').map(lit).collect()
}
fn seq(items: Vec<G>) -> G {
    G::Seq(items)
}
fn phrase(p: &str) -> G {
    seq(words_of(p))
}
fn alt(items: Vec<G>) -> G {
    G::Alt(items)
}

pub const TERMINALS: [&str; 5] = ["UPPER", "LOWER", "NUMBER", "STRING", "DESCLINE"];

/// An optional description: lines starting with `>`.
fn d() -> G {
    opt(r("description"))
}

/// Start symbol: a whole model or a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Model,
    Patch,
    /// A target model (`model/targets/*.tuml`).
    Target,
    /// A model transformation (`model/transformations/*.tuml`).
    Transformation,
}

/// The grammar rules, in order; the first rule is the start symbol.
pub fn rules(start: Start, vocabulary: Option<&Model>) -> Vec<(&'static str, G)> {
    let mut rules = vec![];
    match start {
        Start::Model => rules.push(("model", model_rule())),
        Start::Patch => rules.push(("patch", patch_rule(vocabulary))),
        Start::Transformation => {
            rules.extend(transformation_rules());
            rules.push(("description", plus(r("DESCLINE"))));
            return rules;
        }
        Start::Target => {
            rules.extend(target_rules());
            rules.push(("description", plus(r("DESCLINE"))));
            rules.push(("bound", seq(vec![opt(lit("negative")), r("NUMBER")])));
            return rules;
        }
    }
    rules.extend(common_rules());
    if start == Start::Patch {
        rules.extend(patch_rules(vocabulary));
    }
    reachable(rules)
}

/// The rules reachable from the first, in order: a patch never writes a
/// model's header (`uses`, `libraries`), so its grammar leaves those out.
fn reachable(rules: Vec<(&'static str, G)>) -> Vec<(&'static str, G)> {
    fn refs(g: &G, out: &mut Vec<&'static str>) {
        match g {
            G::Lit(_) => {}
            G::Ref(n) => out.push(n),
            G::Seq(v) | G::Alt(v) => v.iter().for_each(|x| refs(x, out)),
            G::Opt(x) | G::Star(x) => refs(x, out),
        }
    }
    let mut seen: Vec<&'static str> = rules.first().map(|r| r.0).into_iter().collect();
    let mut i = 0;
    while i < seen.len() {
        let mut found = Vec::new();
        for (_, g) in rules.iter().filter(|(n, _)| *n == seen[i]) {
            refs(g, &mut found);
        }
        for n in found {
            if !seen.contains(&n) {
                seen.push(n);
            }
        }
        i += 1;
    }
    rules
        .into_iter()
        .filter(|(n, _)| seen.contains(n))
        .collect()
}

/// Model transformations (`tuml::transformation`).
fn transformation_rules() -> Vec<(&'static str, G)> {
    // One rule for `a` and `an`, so that two places that begin with it
    // are told apart by what follows, not by which copy of it was read.
    let article = || r("article");
    vec![
        (
            "transformation",
            seq(vec![
                lit("Transformation"),
                r("UPPER"),
                lit(","),
                lit("version"),
                r("NUMBER"),
                lit(","),
                lit("from"),
                r("UPPER"),
                star(seq(vec![lit("and"), r("UPPER")])),
                lit("to"),
                r("UPPER"),
                lit("."),
                d(),
                star(alt(vec![r("derived"), r("refusal"), r("mapping")])),
            ]),
        ),
        (
            "refusal",
            seq(vec![
                lit("Refuse"),
                article(),
                r("UPPER"),
                opt(seq(vec![lit("of"), r("UPPER")])),
                opt(seq(vec![lit("at"), r("primary")])),
                lit("if"),
                r("tcondition"),
                lit(":"),
                r("term"),
                lit("."),
                d(),
            ]),
        ),
        (
            "derived",
            seq(vec![
                lit("The"),
                r("name"),
                lit("of"),
                article(),
                r("UPPER"),
                // The class's metamodel, when an earlier source has one of
                // that name.
                opt(seq(vec![lit("of"), r("UPPER")])),
                alt(vec![lit("is"), lit("are")]),
                r("term"),
                lit("."),
                d(),
            ]),
        ),
        (
            "mapping",
            seq(vec![
                lit("Make"),
                article(),
                r("UPPER"),
                opt(r("label")),
                lit("from"),
                r("source"),
                star(seq(vec![lit("and"), r("source")])),
                // `when CONDITION`: the mapping applies only if it holds.
                opt(seq(vec![lit("when"), r("tcondition")])),
                // `.` for a class with no attributes.
                alt(vec![
                    seq(vec![lit(":"), d(), plus(r("item"))]),
                    seq(vec![lit("."), d()]),
                ]),
            ]),
        ),
        (
            "source",
            seq(vec![
                article(),
                r("UPPER"),
                opt(seq(vec![lit("of"), r("UPPER")])),
                opt(seq(vec![lit("("), lit("the"), r("name"), lit(")")])),
            ]),
        ),
        (
            "label",
            seq(vec![lit(","), lit("the"), r("name"), lit(",")]),
        ),
        (
            "item",
            seq(vec![lit("-"), r("name"), lit(":"), r("term"), d()]),
        ),
        (
            "term",
            seq(vec![
                r("part"),
                star(seq(vec![phrase("followed by"), r("part")])),
            ]),
        ),
        (
            "part",
            seq(vec![
                r("primary"),
                star(seq(vec![lit("minus"), r("primary")])),
                opt(seq(vec![phrase("indented by"), r("NUMBER")])),
            ]),
        ),
        (
            "tcases",
            alt(vec![
                seq(vec![
                    lit("("),
                    plus(seq(vec![r("term"), lit("if"), r("tcondition"), lit(",")])),
                    lit("otherwise"),
                    r("term"),
                    lit(")"),
                ]),
                seq(vec![lit("("), r("term"), lit(")")]),
            ]),
        ),
        (
            "primary",
            alt(vec![
                r("tcases"),
                r("NUMBER"),
                // `negative 18`, or `negative the value of …`: negated.
                seq(vec![lit("negative"), r("primary")]),
                r("STRING"),
                lit("true"),
                lit("false"),
                lit("nothing"),
                // Line breaks, which a quoted text cannot hold.
                phrase("a new line"),
                phrase("a blank line"),
                // `the texts "a", "b" and "c"`: a list of texts.
                seq(vec![
                    phrase("the texts"),
                    r("STRING"),
                    star(seq(vec![lit(","), r("STRING")])),
                    opt(seq(vec![lit("and"), r("STRING")])),
                ]),
                seq(vec![lit("whether"), r("tcondition")]),
                seq(vec![
                    article(),
                    r("UPPER"),
                    opt(r("label")),
                    lit("from"),
                    r("primary"),
                    star(seq(vec![lit(","), lit("and"), r("primary")])),
                ]),
                // `an Atom with text "self"`: an instance, its fields in
                // order, `and` before the last.
                seq(vec![
                    article(),
                    r("UPPER"),
                    lit("with"),
                    r("name"),
                    r("primary"),
                    star(seq(vec![lit(","), r("name"), r("primary")])),
                    opt(seq(vec![lit("and"), r("name"), r("primary")])),
                ]),
                seq(vec![
                    phrase("for each"),
                    r("name"),
                    lit("of"),
                    r("primary"),
                    // A second list walked side by side.
                    opt(seq(vec![
                        phrase("and each"),
                        r("name"),
                        lit("of"),
                        r("primary"),
                    ])),
                    opt(seq(vec![phrase("such that"), r("tcondition")])),
                    lit(","),
                    r("primary"),
                ]),
                seq(vec![
                    lit("each"),
                    alt(vec![
                        seq(vec![r("UPPER"), phrase("identified by"), r("primary")]),
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("primary"),
                            opt(seq(vec![phrase("such that"), r("tcondition")])),
                            opt(seq(vec![phrase("sorted by"), r("primary")])),
                        ]),
                    ]),
                ]),
                seq(vec![
                    lit("the"),
                    alt(vec![
                        seq(vec![
                            alt(vec![
                                lit("first"),
                                lit("last"),
                                lit("number"),
                                lit("concatenation"),
                            ]),
                            lit("of"),
                            r("primary"),
                        ]),
                        seq(vec![
                            alt(vec![
                                phrase("snake case"),
                                phrase("kebab case"),
                                phrase("camel case"),
                                phrase("constant case"),
                                lit("words"),
                                lit("plural"),
                            ]),
                            lit("of"),
                            r("primary"),
                        ]),
                        seq(vec![r("UPPER"), phrase("identified by"), r("primary")]),
                        // `the distinct currency of …`, and `the distinct of
                        // the query`: an attribute named `distinct`.
                        seq(vec![
                            lit("distinct"),
                            alt(vec![seq(vec![r("name"), lit("of")]), lit("of")]),
                            r("primary"),
                        ]),
                        // `the part of the values before the value`: the
                        // elements before one of them.
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("primary"),
                            opt(seq(vec![lit("before"), r("primary")])),
                        ]),
                        r("name"),
                    ]),
                ]),
            ]),
        ),
        (
            "tcondition",
            seq(vec![
                r("tclause"),
                alt(vec![
                    star(seq(vec![lit("and"), r("tclause")])),
                    plus(seq(vec![lit("or"), r("tclause")])),
                ]),
            ]),
        ),
        (
            "tclause",
            alt(vec![
                seq(vec![lit("not"), lit("("), r("tcondition"), lit(")")]),
                seq(vec![lit("("), r("tcondition"), lit(")")]),
                seq(vec![
                    lit("there"),
                    lit("is"),
                    article(),
                    alt(vec![
                        seq(vec![
                            r("UPPER"),
                            lit("within"),
                            r("term"),
                            opt(seq(vec![phrase("such that"), r("tcondition")])),
                        ]),
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("term"),
                            phrase("such that"),
                            r("tcondition"),
                        ]),
                    ]),
                ]),
                seq(vec![
                    r("term"),
                    lit("has"),
                    alt(vec![article(), lit("no")]),
                    r("name"),
                ]),
                seq(vec![r("term"), lit("is"), article(), r("UPPER")]),
                seq(vec![r("term"), lit("is"), r("relation"), r("term")]),
            ]),
        ),
        (
            "relation",
            alt(vec![
                phrase("equal to"),
                phrase("not equal to"),
                phrase("greater than"),
                phrase("less than"),
                phrase("at least"),
                phrase("at most"),
            ]),
        ),
        ("article", alt(vec![lit("a"), lit("an")])),
        ("name", plus(r("LOWER"))),
    ]
}

/// Target models: storage, reserved words and statuses (`tuml::target`).
fn target_rules() -> Vec<(&'static str, G)> {
    vec![
        (
            "target",
            seq(vec![
                lit("Target"),
                r("UPPER"),
                lit(","),
                lit("version"),
                r("NUMBER"),
                lit("."),
                d(),
                opt(r("language")),
                r("storage"),
                opt(r("values")),
                opt(r("reserved")),
                opt(r("statuses")),
                opt(r("refused")),
                opt(r("emulated")),
                opt(r("idioms")),
            ]),
        ),
        (
            "idioms",
            seq(vec![
                lit("Idioms"),
                lit(":"),
                plus(seq(vec![
                    lit("-"),
                    alt(crate::tuml::target::IDIOMS
                        .iter()
                        .map(|(_, w)| phrase(w))
                        .collect()),
                    r("description"),
                ])),
            ]),
        ),
        (
            "storage",
            seq(vec![
                phrase("Integers are stored"),
                alt(vec![
                    phrase("as unbounded integers ."),
                    phrase("in registers exactly as wide as their range ."),
                    seq(vec![
                        phrase("in the first type that holds their range :"),
                        plus(r("storage_type")),
                    ]),
                ]),
            ]),
        ),
        (
            "values",
            seq(vec![
                phrase("Values are written :"),
                plus(seq(vec![
                    lit("-"),
                    alt(crate::tuml::target::VALUES
                        .iter()
                        .map(|(_, w)| phrase(w))
                        .collect()),
                    lit(":"),
                    r("STRING"),
                ])),
            ]),
        ),
        (
            "storage_type",
            seq(vec![
                lit("-"),
                r("STRING"),
                lit(":"),
                alt(vec![lit("signed"), lit("unsigned")]),
                r("NUMBER"),
                lit("bits"),
                lit(","),
                lit("from"),
                r("bound"),
                lit("to"),
                r("bound"),
                opt(seq(vec![
                    phrase(", also written"),
                    r("STRING"),
                    star(seq(vec![lit(","), r("STRING")])),
                ])),
            ]),
        ),
        (
            "language",
            seq(vec![
                lit("Language"),
                lit(":"),
                plus(seq(vec![lit("-"), r("fact"), d()])),
            ]),
        ),
        (
            "fact",
            alt(crate::tuml::target::facts()
                .iter()
                .map(|(_, w)| phrase(w))
                .collect()),
        ),
        (
            "reserved",
            seq(vec![
                phrase("Reserved words , written with the"),
                alt(vec![
                    seq(vec![
                        lit("prefix"),
                        r("STRING"),
                        opt(seq(vec![phrase("and the suffix"), r("STRING")])),
                    ]),
                    seq(vec![lit("suffix"), r("STRING")]),
                ]),
                lit(":"),
                r("STRING"),
                star(seq(vec![lit(","), r("STRING")])),
                lit("."),
            ]),
        ),
        (
            "statuses",
            seq(vec![lit("Statuses"), lit(":"), plus(r("status"))]),
        ),
        (
            "status",
            seq(vec![
                lit("-"),
                r("outcome"),
                lit(":"),
                r("STRING"),
                r("description"),
            ]),
        ),
        (
            "refused",
            seq(vec![
                lit("Refused"),
                lit(":"),
                plus(seq(vec![lit("-"), r("construct"), r("description")])),
            ]),
        ),
        (
            "emulated",
            seq(vec![
                lit("Emulated"),
                lit(":"),
                plus(seq(vec![
                    lit("-"),
                    alt(vec![
                        phrase("lists unrolled"),
                        phrase("quantifiers as loops"),
                    ]),
                    r("description"),
                ])),
            ]),
        ),
        (
            "construct",
            alt(vec![
                phrase("an integer without a range"),
                phrase("a range wider than 32 bits"),
                phrase("a value without an initial value"),
                phrase("a decimal"),
                lit("text"),
                phrase("an identifier"),
                phrase("a reference to an object"),
                phrase("an optional value"),
                phrase("several values"),
                phrase("a list without a maximum"),
                phrase("an association"),
                phrase("a class hierarchy"),
                phrase("a call to an operation"),
                phrase("a recursive operation"),
                phrase("a value computed in rounds"),
            ]),
        ),
        (
            "outcome",
            alt(vec![
                lit("ok"),
                phrase("invalid argument"),
                phrase("out of range"),
                phrase("not allowed"),
                lit("refused"),
                phrase("rule broken"),
            ]),
        ),
    ]
}

fn model_rule() -> G {
    seq(vec![
        lit("Model"),
        r("UPPER"),
        lit(","),
        lit("version"),
        r("NUMBER"),
        opt(seq(vec![lit(","), r("uses")])),
        lit("."),
        d(),
        star(r("declaration")),
    ])
}

fn patch_rule(vocabulary: Option<&Model>) -> G {
    let (name, version) = match vocabulary {
        Some(m) => (lit(&m.name), lit(&m.version.to_string())),
        None => (r("UPPER"), r("NUMBER")),
    };
    seq(vec![
        lit("Patch"),
        lit("for"),
        name,
        lit(","),
        lit("version"),
        version,
        lit("."),
        d(),
        plus(r("operation")),
    ])
}

fn article_for(name: &str) -> &'static str {
    let first = name.chars().next().unwrap_or('x').to_ascii_lowercase();
    if "aeiou".contains(first) { "an" } else { "a" }
}

fn quoted(rule_name: &str) -> String {
    format!("\"{}\"", words(rule_name))
}

fn patch_rules(vocabulary: Option<&Model>) -> Vec<(&'static str, G)> {
    let mut operations = vec![
        seq(vec![lit("Add"), lit(":"), plus(r("patch_declaration"))]),
        seq(vec![lit("Replace"), lit(":"), plus(r("replacement"))]),
        seq(vec![lit("Remove"), r("removable"), lit(".")]),
    ];
    // Only a model with instances has values of instances to change.
    if vocabulary.is_none_or(|m| !m.instances.is_empty()) {
        operations.push(seq(vec![lit("Change"), lit(":"), plus(r("instance"))]));
    }
    // Only a model with operations has operations to remove.
    if vocabulary.is_none_or(|m| !m.operations.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove operation"),
            r("removable_operation"),
            lit("."),
        ]));
    }
    // Only a model with queries has queries to remove.
    if vocabulary.is_none_or(|m| !m.queries.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove query"),
            r("removable_query"),
            lit("."),
        ]));
    }
    // Only a model with requirements has requirements to remove.
    if vocabulary.is_none_or(|m| !m.requirements.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove requirement"),
            r("removable_requirement"),
            lit("."),
        ]));
    }
    operations.push(seq(vec![phrase("Remove from"), r("removal")]));
    // Declarations to another model (a patch of its own; step 32b).
    operations.push(seq(vec![
        lit("Move"),
        r("removable"),
        star(seq(vec![alt(vec![lit(","), lit("and")]), r("removable")])),
        lit("to"),
        r("UPPER"),
        lit("."),
        d(),
    ]));
    // Models of the directory the model then uses (step 38a).
    operations.push(seq(vec![
        lit("Use"),
        r("UPPER"),
        star(seq(vec![alt(vec![lit(","), lit("and")]), r("UPPER")])),
        lit("."),
    ]));
    let mut rules = vec![
        ("operation", alt(operations)),
        (
            "patch_declaration",
            alt(vec![
                r("enumeration"),
                r("class"),
                r("rule"),
                r("derived"),
                r("patch_statemachine"),
                r("association"),
                r("bridge"),
                r("query"),
                r("requirement"),
                r("code_element"),
                r("instance"),
                r("preference"),
            ]),
        ),
        (
            "patch_statemachine",
            seq(vec![
                r("machine_head"),
                opt(r("states")),
                star(r("transition")),
            ]),
        ),
    ];
    match vocabulary {
        None => rules.extend([
            (
                "replacement",
                alt(vec![
                    r("enumeration"),
                    r("class"),
                    r("rule"),
                    r("derived"),
                    r("statemachine"),
                    r("association"),
                    r("bridge"),
                    r("query"),
                    r("requirement"),
                    r("code_element"),
                    r("instance"),
                    r("preference"),
                ]),
            ),
            ("removable", r("UPPER")),
            ("removable_operation", r("name")),
            ("removable_query", r("name")),
            ("removable_requirement", r("STRING")),
            (
                "removal",
                alt(vec![
                    seq(vec![
                        phrase("state machine"),
                        r("UPPER"),
                        lit("for"),
                        r("small_article"),
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("machine_item")])),
                    ]),
                    seq(vec![
                        r("small_article"),
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("type_item")])),
                    ]),
                    seq(vec![
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("name")])),
                    ]),
                ]),
            ),
            (
                "machine_item",
                alt(vec![
                    seq(vec![lit("state"), r("UPPER")]),
                    seq(vec![
                        r("trigger"),
                        lit(","),
                        r("UPPER"),
                        lit("becomes"),
                        r("UPPER"),
                    ]),
                ]),
            ),
            (
                "type_item",
                alt(vec![
                    seq(vec![lit("Rule"), r("STRING")]),
                    seq(vec![lit("Preference"), r("STRING")]),
                    seq(vec![lit("the"), r("name")]),
                    seq(vec![phrase("State machine"), r("UPPER")]),
                    r("UPPER"),
                    r("name"),
                ]),
            ),
        ]),
        Some(m) => rules.extend(vocabulary_rules(m)),
    }
    rules
}

// ---------------------------------------------------------------- emitters

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// ISO-style EBNF, as in `model/grammar/tuml.ebnf`.
fn literals(g: &G, out: &mut std::collections::BTreeSet<String>) {
    match g {
        G::Lit(s) => {
            out.insert(s.clone());
        }
        G::Ref(_) => {}
        G::Seq(v) | G::Alt(v) => v.iter().for_each(|x| literals(x, out)),
        G::Opt(x) | G::Star(x) => literals(x, out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(g: &G, out: &mut Vec<&'static str>) {
        match g {
            G::Lit(_) => {}
            G::Ref(n) => out.push(n),
            G::Seq(v) | G::Alt(v) => v.iter().for_each(|x| refs(x, out)),
            G::Opt(x) | G::Star(x) => refs(x, out),
        }
    }

    fn shop() -> Model {
        let text = include_str!("../../../model/domain/shop.tuml");
        crate::tuml::parse(text).unwrap()
    }

    #[test]
    fn every_reference_is_defined_once() {
        let m = shop();
        for start in [Start::Model, Start::Patch] {
            for vocabulary in [None, Some(&m)] {
                let rules = rules(start, vocabulary);
                let names: Vec<_> = rules.iter().map(|r| r.0).collect();
                for (i, n) in names.iter().enumerate() {
                    assert!(!names[..i].contains(n), "rule {n} defined twice");
                }
                for (n, g) in &rules {
                    let mut used = Vec::new();
                    refs(g, &mut used);
                    for u in used {
                        assert!(
                            names.contains(&u) || TERMINALS.contains(&u),
                            "{n} refers to undefined {u}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn exports_are_deterministic_and_name_every_rule() {
        let m = shop();
        let rules = rules(Start::Patch, Some(&m));
        for text in [ebnf(&rules), gbnf(&rules), lark(&rules)] {
            for (n, _) in &rules {
                assert!(text.contains(&n.replace('_', "-")) || text.contains(n));
            }
        }
        assert_eq!(gbnf(&rules), gbnf(&super::rules(Start::Patch, Some(&m))));
        assert!(gbnf(&rules).starts_with("# Generated"));
        assert!(gbnf(&rules).contains("root ::= ws patch\n"));
    }

    #[test]
    fn vocabulary_restricts_removals_to_existing_names() {
        let m = shop();
        let text = lark(&rules(Start::Patch, Some(&m)));
        assert!(text.contains("removable: (\"Currency\" | \"Customer\" | \"Order\" | \"Places\")"));
        assert!(text.contains("\"Patch\" \"for\" \"Shop\" \",\" \"version\" \"1\""));
    }
}
