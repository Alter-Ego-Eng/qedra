//! The sentences of changes and hazards (step 64e): facts
//! (`model/self/telling.tuml`) said by the printing grammar
//! `model/grammar/telling.print.ebnf`. Nothing is worded here.

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse::print;
use qed_model::grammars::PrintingGrammar;
use qed_model::telling::{ChangeTold, HazardTold};

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "telling.print",
        include_str!("../../../model/grammar/telling.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/telling.print.ebnf: {e}"))
});

fn said(rule: &str, facts: serde_json::Result<serde_json::Value>) -> String {
    let value = facts.expect("facts are JSON");
    print(&GRAMMAR, rule, &value).unwrap_or_else(|e| panic!("telling.print.ebnf: {e}: {value}"))
}

/// `change the attribute rate of Pump: "1200" becomes "1500"`.
pub fn change(facts: &ChangeTold) -> String {
    said("change", serde_json::to_value(facts))
}

/// `removes the class Order: its stored objects are lost`.
pub fn hazard(facts: &HazardTold) -> String {
    said("hazard", serde_json::to_value(facts))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use qed_model::ir::Model;
    use qed_model::tuml::{self, workspace};

    use crate::{compare, oracle, risk};

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// The model of a text of that directory; none when it does not read alone.
    fn model(dir: &Path, text: &str) -> Option<Model> {
        let used = workspace::used_models_from(text.to_string(), || workspace::models_in(dir));
        tuml::parse_with(text, &used.ok()?).ok()
    }

    /// Both sentences of every change from one text to another; how many.
    fn same(dir: &Path, old: &str, new: &str, seen: &mut BTreeSet<String>) -> usize {
        let (Some(old), Some(new)) = (model(dir, old), model(dir, new)) else {
            return 0;
        };
        let c = compare(&old, &new).unwrap();
        for i in &c.items {
            assert_eq!(i.sentence, oracle::change(i));
        }
        let made = risk::every_hazard(&c);
        let was = oracle::hazards(&c);
        let is: Vec<_> = made
            .iter()
            .map(|h| (h.category, h.sentence.clone()))
            .collect();
        assert_eq!(is, was);
        for h in &made {
            let t = &h.told;
            seen.insert(format!("{:?} {:?} {:?}", t.kind, t.consequence, t.aspect));
        }
        c.items.len() + made.len()
    }

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    /// The old sentences and those of the grammar, byte for byte: on every
    /// recorded session, on every model that comes, goes or becomes another
    /// one, and on edits of the models that reach the other sentences.
    #[test]
    fn the_grammar_says_what_rust_said() {
        let (mut n, mut seen) = (0, BTreeSet::new());
        for e in std::fs::read_dir(format!("{ROOT}/model/sessions")).unwrap() {
            let dir = e.unwrap().path();
            let before = Path::new(ROOT).join(read(&dir.join("model")).trim());
            if let Ok(after) = std::fs::read_to_string(dir.join("result.tuml")) {
                n += same(before.parent().unwrap(), &read(&before), &after, &mut seen);
            }
        }
        assert!(n > 500, "{n}");
        for dir in ["model/domain", "model/fixtures", "model/fixtures/study"] {
            let dir = Path::new(ROOT).join(dir);
            let mut all: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
                .map(|p| read(&p))
                .collect();
            all.sort();
            for (i, text) in all.iter().enumerate() {
                let head = text.lines().next().unwrap();
                let other = &all[(i + 1) % all.len()];
                let rest = other.split_once('\n').unwrap().1;
                for new in [format!("{head}\n"), format!("{head}\n{rest}")] {
                    n += same(&dir, text, &new, &mut seen) + same(&dir, &new, text, &mut seen);
                }
                for (from, to) in EDITS {
                    let new = text.replace(from, to);
                    if new != *text {
                        n += same(&dir, text, &new, &mut seen) + same(&dir, &new, text, &mut seen);
                    }
                }
            }
        }
        assert!(n > 5000, "{n}");
        // Every kind of sentence was reached.
        let missing: Vec<&&str> = KINDS.iter().filter(|k| !seen.contains(**k)).collect();
        assert!(missing.is_empty(), "{missing:#?}\nof {seen:#?}");
    }

    const EDITS: &[(&str, &str)] = &[
        ("from 0 to ", "from 1 to "),
        ("from 0 to 1", "from 0 to 9"),
        ("initially 0", "initially 1"),
        (", personal data", ""),
        (", personal data", ", secret"),
        ("is at most", "is less than"),
        ("is greater than", "is at most"),
        ("is less than", "is greater than"),
        ("at most 1", "at most 2"),
        ("optional ", ""),
        ("text of at most", "optional text of at most"),
        (": integer from 0 to 9", ": optional integer from 0 to 9"),
        (" if the ", " if not the "),
        ("status", "condition"),
        ("Running", "Going"),
        ("rate", "speed"),
        ("Order", "Purchase"),
        ("EUR", "EURO"),
        ("then set", "then set the alarm to None and set"),
        ("> ", "> So: "),
        ("may read", "may change"),
        ("Running becomes Paused", "Running becomes Idle"),
        (
            "on air detected, Running becomes OutOfService",
            "on air trapped, Running becomes OutOfService",
        ),
        (
            "with dose (integer from 1 to 100)",
            "with dose (integer from 1 to 90)",
        ),
        (
            " if the remaining is greater than 100 and the delivered is at most 4900",
            "",
        ),
    ];

    const KINDS: &[&str] = &[
        "Class Lost None",
        "Class Renamed None",
        "Attribute Lost None",
        "Attribute Missing None",
        "Attribute Renamed None",
        "Attribute Converted Some(TypeOfValues)",
        "Attribute Converted Some(Secrecy)",
        "Attribute Exposed Some(Secrecy)",
        "Attribute Exposed Some(Privacy)",
        "Attribute MayNotFit Some(HowMany)",
        "Attribute MayNotFit Some(Bounds)",
        "Attribute AcceptsMore Some(Bounds)",
        "Attribute NeedsMemory None",
        "Attribute StartsOtherwise None",
        "Rule RuleGone None",
        "Rule RuleChanged None",
        "Rule MayNotFit None",
        "State Converted None",
        "Transition ConditionGone None",
        "Transition ConditionChanged None",
        "Transition ConditionReversed Some(Comparison)",
        "Transition ConditionWeaker Some(Comparison)",
        "Transition ConditionStricter Some(Comparison)",
        "Transition BehavesOtherwise Some(Doing)",
        "Transition CallsOtherwise Some(Parameters)",
        "Transition NoLongerHappens Some(BecomesOther)",
        "Transition NoLongerHappens Some(BecomesNone)",
        "Transition NoLongerHappens Some(EventRefused)",
        "Choice Converted None",
        "Right MayDoMore None",
        "Right Withdrawn None",
        "Operation CallsOtherwise None",
        "Operation Withdrawn None",
        "Query Withdrawn None",
        "Query CallsOtherwise None",
        "Association MayNotFit None",
    ];
}
