//! The choices of the grammars qed reads text with that the next word does
//! not decide, each with its reason: `model/grammar/lookahead.tuml` (step
//! 54f), compiled in. `qed grammar NAME --check` compares them with the
//! LL(1) conflicts [`super::analyse`] finds.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use crate::instances::Datum;

/// Rules whose choice the next word does not decide, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The instance's name (`Comparisons`).
    pub name: String,
    pub rules: Vec<String>,
    /// The instance's description: why the parser reads further.
    pub reason: String,
}

struct Catalogue {
    /// The grammars whose choices are checked.
    grammars: BTreeSet<String>,
    /// The choices listed for each grammar.
    choices: BTreeMap<String, Vec<Choice>>,
    /// The groups of words that may go on with a value, for each grammar.
    suffixes: BTreeMap<String, Vec<BTreeSet<String>>>,
}

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(|| {
    let model = crate::tuml::parse(include_str!("../../../../model/grammar/lookahead.tuml"))
        .expect("the lookahead catalogue parses");
    let mut c = Catalogue {
        grammars: BTreeSet::new(),
        choices: BTreeMap::new(),
        suffixes: BTreeMap::new(),
    };
    for i in &model.instances {
        let texts = |f: &str| -> Vec<String> {
            match i
                .slots
                .iter()
                .find(|s| s.feature == format!("{}.{f}", i.class))
                .map(|s| &s.value)
            {
                Some(Datum::ListDatum { items }) => items
                    .iter()
                    .filter_map(|d| match d {
                        Datum::TextDatum { value } => Some(value.clone()),
                        _ => None,
                    })
                    .collect(),
                Some(Datum::TextDatum { value }) => vec![value.clone()],
                _ => Vec::new(),
            }
        };
        match i.class.as_str() {
            "Grammar" => {
                c.grammars.extend(texts("name"));
            }
            "Choice" => {
                let choice = Choice {
                    name: i.name.clone(),
                    rules: texts("rules"),
                    reason: i.description.clone().unwrap_or_default(),
                };
                for g in texts("grammars") {
                    c.choices.entry(g).or_default().push(choice.clone());
                }
            }
            "Suffix" => {
                for g in texts("grammars") {
                    c.suffixes
                        .entry(g)
                        .or_default()
                        .push(texts("words").into_iter().collect());
                }
            }
            _ => {}
        }
    }
    c
});

/// Whether the choices of a grammar are checked: it is one qed reads text
/// with.
pub fn checked(grammar: &str) -> bool {
    CATALOGUE.grammars.contains(grammar)
}

/// The groups of words of a grammar that may go on with a value (`such`
/// and `sorted`): a value followed by one must not end where it could go
/// on with a word of its group ([`super::bnf`] writes the rule in).
pub fn suffixes(grammar: &str) -> Vec<BTreeSet<String>> {
    CATALOGUE.suffixes.get(grammar).cloned().unwrap_or_default()
}

/// The choices listed for a grammar.
pub fn listed(grammar: &str) -> &'static [Choice] {
    CATALOGUE.choices.get(grammar).map_or(&[], Vec::as_slice)
}

/// What the check finds: conflicts not listed, and rules listed that no
/// longer conflict.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    pub unlisted: Vec<String>,
    pub stale: Vec<String>,
}

/// The LL(1) conflicts of a grammar against the choices listed for it.
pub fn compare<'a>(grammar: &str, conflicts: impl IntoIterator<Item = &'a String>) -> Comparison {
    let conflicts: BTreeSet<&str> = conflicts.into_iter().map(String::as_str).collect();
    let listed: BTreeSet<&str> = listed(grammar)
        .iter()
        .flat_map(|c| c.rules.iter().map(String::as_str))
        .collect();
    Comparison {
        unlisted: conflicts
            .difference(&listed)
            .map(|r| (*r).to_string())
            .collect(),
        stale: listed
            .difference(&conflicts)
            .map(|r| (*r).to_string())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_names_a_checked_grammar_and_gives_its_reason() {
        assert!(checked("model") && checked("patch") && !checked("c.print"));
        for (g, choices) in &CATALOGUE.choices {
            assert!(checked(g), "{g} is not a grammar of the catalogue");
            for c in choices {
                assert!(!c.rules.is_empty(), "{} lists no rule", c.name);
                assert!(!c.reason.trim().is_empty(), "{} gives no reason", c.name);
            }
        }
    }

    /// qed's own grammars: each choice the next word does not decide is
    /// listed with its reason, and nothing listed is decided by it. A
    /// grammar with suffixes is checked by its LR(1) automaton instead
    /// (`lr1`), and lists no choice.
    #[test]
    fn qed_s_grammars_agree_with_the_catalogue() {
        use crate::grammar::{Start, analyse, bnf, printing, rules};
        assert!(!suffixes("transformation").is_empty());
        assert!(listed("transformation").is_empty());
        for (name, start) in [
            ("model", Start::Model),
            ("patch", Start::Patch),
            ("target", Start::Target),
        ] {
            let g = bnf(&printing::from_rules(name, &rules(start, None)));
            let c = compare(name, analyse(&g).conflicts.keys());
            assert_eq!(c, Comparison::default(), "{name}");
        }
    }

    #[test]
    fn conflicts_not_listed_and_listings_out_of_date_are_found() {
        let conflicts = ["clause".to_string(), "invented".to_string()];
        let c = compare("model", &conflicts);
        assert_eq!(c.unlisted, ["invented"]);
        assert!(c.stale.contains(&"states.6".to_string()));
        assert!(!c.stale.contains(&"clause".to_string()));
    }
}
