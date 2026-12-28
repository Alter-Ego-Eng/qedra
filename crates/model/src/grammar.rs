//! The model and patch grammar as data, exported for grammar-constrained
//! decoding: EBNF (people, prompts), GBNF (llama.cpp and compatible engines)
//! and Lark (Earley parsers and hosted CFG decoding).
//!
//! The exported grammars are wider than the Rust parser (context rules of the
//! parser are not expressed), and narrower in spacing (a word needs a space before it, also
//! after a comma or a colon): they prevent malformed output, the parser stays
//! normative. `scripts/check-grammar-engines.py` compares them with it in the
//! engines that use them.
//!
//! With a vocabulary (a model), the positions that must name existing elements
//! (what a patch removes or replaces, and the model name and version) only
//! accept the model's names: an LLM cannot invent a target.

use crate::ir::Model;
use crate::language::{Grammar, Language, Role, Word};
use crate::tuml::names::{last_segment, words};

pub mod modules;

mod bnf;
pub mod certificates;
mod closed;
pub mod compiled;
mod exports;
pub mod free_text;
pub mod lookahead;
pub mod lr1;
pub mod mapping;
pub mod printing;
pub mod push;
pub mod python;
pub mod reading;
pub mod recognize;
mod schema;
pub mod step_text;
pub mod typescript;
pub mod unparse;
pub mod words;

mod vocabulary;
pub use bnf::{Analysis, analyse, bnf};
pub use exports::*;
pub use modules::Module;
pub use schema::json_schema;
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

/// The grammar rules, in order; the first rule is the start symbol: the
/// rules of the grammar's modules, one after the other.
pub fn rules(start: Start, vocabulary: Option<&Model>) -> Vec<(&'static str, G)> {
    let rules: Vec<_> = modules::modules(start, vocabulary)
        .into_iter()
        .flat_map(|m| m.rules)
        .collect();
    match start {
        Start::Model | Start::Patch => reachable(rules),
        Start::Target | Start::Transformation => rules,
    }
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

fn article_for(name: &str) -> &'static str {
    let first = name.chars().next().unwrap_or('x').to_ascii_lowercase();
    if "aeiou".contains(first) { "an" } else { "a" }
}

fn quoted(rule_name: &str) -> String {
    format!("\"{}\"", words(rule_name))
}

// ---------------------------------------------------------------- emitters

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// ISO-style EBNF, as in `model/grammar/qed/`.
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
        assert!(gbnf(&rules).contains("root ::= patch-open ws\n"));
    }

    #[test]
    fn vocabulary_restricts_removals_to_existing_names() {
        let m = shop();
        let text = lark(&rules(Start::Patch, Some(&m)));
        let names = "( WS \"Currency\" | WS \"Customer\" | WS \"Order\" | WS \"Places\" )";
        assert!(text.contains(&format!("removable: {names}\n")), "{text}");
        let head = "ws \"Patch\" WS \"for\" WS \"Shop\" ws \",\" WS \"version\" WS \"1\"";
        assert!(text.contains(head), "{text}");
    }

    /// The words a name cannot hold are spelled out of the names' words.
    #[test]
    fn exports_leave_the_language_s_words_out_of_names() {
        assert_eq!(
            exports::word_but(&["a", "to"], "", |c| c.to_string()),
            "[b-su-z][a-z0-9]*|a([0-9a-z][a-z0-9]*)|t([0-9a-np-z][a-z0-9]*|o([0-9a-z][a-z0-9]*))?"
        );
        let text = gbnf(&rules(Start::Patch, None));
        assert!(text.contains("verb-open ::= ") || text.contains("verb ::= sp verb-word "));
        // Any word goes in a grammar that is not of models or patches.
        let other = lark(&rules(Start::Transformation, None));
        assert!(other.contains("LOWER: /[a-z][a-z0-9]*/\n"));
    }

    /// A word needs a space before it, except where a bracket opens.
    #[test]
    fn exports_write_the_spaces_between_words() {
        let one = |g: G| gbnf(&[("one", g), ("two", opt(r("LOWER")))]);
        let body = |text: String| text.lines().skip(2).collect::<Vec<_>>().join("\n");
        let starts = |g: G, expected: &str| {
            let text = body(one(g));
            assert!(text.starts_with(expected), "{text}");
        };
        starts(
            phrase("no two ,"),
            "one-open ::= ws \"no\" sp \"two\" ws \",\"\n",
        );
        starts(
            seq(vec![lit("("), r("two"), lit("x"), r("two")]),
            "one ::= ws \"(\" two-open sp \"x\" two\ntwo-open ::= ( ws lower )?\ntwo ::= ( sp lower )?\n",
        );
        // What follows an optional part is at the bracket only without it.
        starts(
            seq(vec![lit("("), opt(lit("not")), lit("x")]),
            "one ::= ws \"(\" ( ws \"not\" sp \"x\" | ws \"x\" )\n",
        );
        starts(
            star(r("LOWER")),
            "one-open ::= ( ws lower ( sp lower )* )?\n",
        );
    }
}
