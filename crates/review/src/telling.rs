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
    use qed_model::library::{Alteration, ElementKind as Of};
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
        // Rust did not look at the states around one for the event of a
        // transition that is removed.
        let nested = |m: &Model| {
            let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
            machines.flat_map(|s| &s.states).any(|s| s.parent.is_some())
        };
        let nested = nested(&old) || nested(&new);
        let mut was = oracle::hazards(&c);
        was.retain(|(_, s)| !nested || !(s.contains(": on ") || s.contains(": the event ")));
        let is: Vec<_> = made
            .iter()
            .filter(|h| {
                let t = &h.told;
                !nested || t.kind != Of::Transition || t.alteration != Alteration::Removed
            })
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
        for (a, b) in [(LAMP, INSIDE), (INSIDE, LAMP), (INSIDE, OUTSIDE)] {
            n += same(Path::new(ROOT), a, b, &mut seen);
        }
        assert!(n > 5000, "{n}");
        // Every kind of sentence was reached.
        let missing: Vec<&&str> = KINDS.iter().filter(|k| !seen.contains(**k)).collect();
        assert!(missing.is_empty(), "{missing:#?}\nof {seen:#?}");
    }

    const LAMP: &str = "Model M, version 1.\n\nA Lamp has:\n  - warm: boolean, initially false\n\nState machine Light for a Lamp:\n  - states: Off (initial), On, Dim\n  - on press, Off becomes On\n  - on dim, On becomes Dim\n  - on press, On becomes Off\n  - on press, Dim becomes Off\n";
    const INSIDE: &str = "Model M, version 1.\n\nA Lamp has:\n  - warm: boolean, initially false\n\nState machine Light for a Lamp:\n  - states: Off (initial), On\n  - inside On: Bright (initial), Dim\n  - entering On, set the warm to true\n  - on press, Off becomes On\n  - on dim, On stays and moves to Dim\n  - on press, On becomes Off\n";
    const OUTSIDE: &str = "Model M, version 1.\n\nA Lamp has:\n  - warm: boolean, initially false\n\nState machine Light for a Lamp:\n  - states: Off (initial), Lit\n  - inside Lit: Bright (initial), Dim\n  - entering Lit, set the warm to false\n  - on press, Off becomes Lit\n  - on dim, Lit stays and moves to Dim\n  - on press, Lit becomes Off\n";

    /// What a state around another does for it: an event it takes over is
    /// not lost, and a state that holds others is nowhere stored.
    #[test]
    fn states_around_others_count() {
        let hazards = |a: &str, b: &str| -> Vec<String> {
            let (a, b) = (tuml::parse(a).unwrap(), tuml::parse(b).unwrap());
            let all = risk::every_hazard(&compare(&a, &b).unwrap());
            all.into_iter().map(|h| h.sentence).collect()
        };
        let inside = hazards(LAMP, INSIDE);
        for s in [
            "puts states inside On of Lamp: stored objects in On need to be in one of them",
            "moves the state Dim of Lamp from the machine itself to On: objects in it follow the transitions of the states around it",
            "changes what entering On does, in every transition that does so in Lamp",
        ] {
            assert!(inside.iter().any(|h| h == s), "{s}\n{inside:#?}");
        }
        // `on press, Dim becomes Off` is done by `on press, On becomes Off`.
        assert!(!inside.iter().any(|h| h.contains("press")), "{inside:#?}");
        let named = hazards(INSIDE, &INSIDE.replace("On", "Lit"));
        assert!(!named.iter().any(|h| h.contains("stored")), "{named:#?}");
    }

    /// A requirement met by a state around, or by a transition that enters the
    /// state, is concerned by what the state does when it is entered.
    #[test]
    fn requirements_follow_the_nesting() {
        let met = "\nRequirement \"R-1 lit\" for a Lamp:\n> It is lit.\n  - on press, Off becomes On\n\nRequirement \"R-2 off\" for a Lamp:\n> It is off.\n  - state Off\n\nRequirement \"R-3 on\" for a Lamp:\n> It is on.\n  - state On\n";
        let before = format!("{INSIDE}{met}");
        let of = |after: &str| -> Vec<String> {
            let (a, b) = (tuml::parse(&before).unwrap(), tuml::parse(after).unwrap());
            let all = crate::concerned(&a, &b).unwrap();
            all.into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(
            of(&before.replace("warm to true", "warm to false")),
            ["R-1 lit", "R-3 on"]
        );
        assert_eq!(
            of(&before.replace("Dim\n  - entering", "Dim, Low\n  - entering")),
            ["R-3 on"]
        );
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
        ("email address", "web address"),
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
        "Attribute MayNotFit Some(TypeOfValues)",
        "Attribute MayNotFit Some(Bounds)",
        "Attribute AcceptsMore Some(Bounds)",
        "Attribute NeedsMemory None",
        "Attribute StartsOtherwise None",
        "Rule RuleGone None",
        "Rule RuleChanged None",
        "Rule MayNotFit None",
        "State Converted None",
        "State HoldsOthers None",
        "State FollowsOthers None",
        "StateAction BehavesOtherwise None",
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
