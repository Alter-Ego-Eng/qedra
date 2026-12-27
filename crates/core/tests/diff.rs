//! `diff` of the library (step 60b): what changes in a model as data, enough
//! for a program to say each change without reading a text.

use std::path::Path;

use qed_core::Workspace;
use qed_core::library::{
    Alteration, Change, Difference, ElementKind, Library, Operations as _, Relation, Stake, Stated,
    Strictness, settings,
};
use qed_model::merging;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn library(texts: &[(&str, String)]) -> Library {
    let mut s = settings();
    s.gateless = true;
    let ws = Workspace::new(texts.iter().map(|(n, t)| (*n, t.as_str())));
    Library::open(ws, s).unwrap()
}

fn stairs() -> Library {
    library(&[
        ("stairs.tuml", read("bindings/changes/stairs.tuml")),
        ("rooms.tuml", read("bindings/changes/rooms.tuml")),
    ])
}

fn find<'c>(all: &'c [Change], kind: ElementKind, name: &str) -> &'c Change {
    let of = |c: &&Change| {
        let e = c.new.as_ref().or(c.old.as_ref()).unwrap();
        c.kind == kind && e.name == name
    };
    let found = all.iter().find(of);
    found.unwrap_or_else(|| panic!("{kind:?} {name}: {all:#?}"))
}

/// A difference as a program could say it.
fn said(d: &Difference) -> String {
    let side = |s: &Option<Stated>| match s {
        None => "nothing".to_string(),
        Some(s) => [
            s.subject.clone(),
            s.relation.as_ref().map(|r| format!("{r:?}")),
            s.value.clone().or_else(|| Some(format!("({})", s.text))),
            s.unit.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" "),
    };
    let effect = d.effect.as_ref().map(|e| format!(" [{e:?}]"));
    format!(
        "{}: {} -> {}{}",
        d.property,
        side(&d.old),
        side(&d.new),
        effect.unwrap_or_default()
    )
}

#[test]
fn a_change_says_what_from_what_to_what_with_units() {
    let c = stairs()
        .diff("stairs.tuml", &read("bindings/changes/stairs.after.tuml"))
        .unwrap();
    assert!(c.reads && c.problems.is_empty(), "{:?}", c.problems);
    let of = |kind, name: &str| -> Vec<String> {
        let c = find(&c.changes, kind, name);
        c.differences.iter().map(said).collect()
    };
    assert_eq!(
        of(ElementKind::Rule, "deep enough"),
        ["expr: the tread AtLeast 28 centimetres -> the tread AtLeast 30 centimetres [Stricter]"]
    );
    assert_eq!(
        of(ElementKind::Rule, "easy to climb"),
        [
            "expr: the riser AtMost 17 centimetres -> the riser Less 17 centimetres [Stricter]",
            "expr: the tread AtMost 32 centimetres -> nothing [Looser]",
        ]
    );
    // One rule in another's words: the attribute was called otherwise.
    assert_eq!(
        of(ElementKind::Rule, "no slippery stone"),
        ["expr: the grip AtLeast 11 -> the grip AtLeast 12 [Stricter]"]
    );
    assert_eq!(
        of(ElementKind::Rule, "short enough"),
        ["expr: nothing -> the riser of the step AtMost 18.5 centimetres"]
    );
    assert_eq!(
        of(ElementKind::Attribute, "tread"),
        [
            "range: the tread AtLeast 10 centimetres -> the tread AtLeast 12 centimetres [Stricter]",
            "initial: 28 centimetres -> 30 centimetres",
            "description: (How deep one stands on it.) -> (How deep the foot stands on it.)",
        ]
    );
    assert_eq!(
        of(ElementKind::Attribute, "maker"),
        [
            "multiplicity: optional -> required [Stricter]",
            "length: the length AtMost 40 characters -> the length AtMost 60 characters [Looser]",
        ]
    );
    assert_eq!(
        of(ElementKind::Attribute, "steps"),
        [
            "multiplicity: the number of the steps AtMost 20 -> the number of the steps AtMost 25 [Looser]"
        ]
    );
    assert_eq!(
        of(ElementKind::Preference, "gentle"),
        [
            "condition: the riser AtMost 16 centimetres -> the riser AtMost 15 centimetres [Stricter]",
            "weight: 3 -> 5",
        ]
    );
    assert_eq!(
        of(ElementKind::InstanceValue, "tread"),
        ["value: the tread 30 centimetres -> the tread 31 centimetres"]
    );
    let grip = find(&c.changes, ElementKind::Attribute, "grip");
    assert_eq!(grip.alteration, Alteration::Renamed);
    let old = grip.old.as_ref().unwrap();
    assert_eq!(
        (old.element.as_str(), old.name.as_str()),
        ("Step.slipClass", "slip class")
    );
    assert_eq!(old.owner.as_deref(), Some("Step"));
    assert_eq!(grip.hazards[0].stake, Stake::Interface);
    // Other words that mean the same are no change.
    assert_eq!(c.reworded.len(), 1, "{:?}", c.reworded);
    assert!(c.reworded[0].new.contains("no less than 0.90"));
    assert!(c.page.unwrap().contains("**Meaning unchanged**"));
}

#[test]
fn a_patch_and_a_text_say_the_same() {
    let l = stairs();
    let patch = read("bindings/changes/patch-1");
    let of_patch = l.diff_patch("stairs.tuml", &patch, false).unwrap();
    let text = read("bindings/changes/stairs.tuml")
        .replace("tread is at least 28", "tread is at least 30");
    let of_text = l.diff("stairs.tuml", &text).unwrap();
    assert_eq!(of_patch, of_text);
    assert_eq!(of_patch.changes.len(), 1);
    let d = &of_patch.changes[0].differences[0];
    let new = d.new.as_ref().unwrap();
    assert_eq!(new.feature.as_deref(), Some("Step.tread"));
    assert_eq!(new.relation, Some(Relation::AtLeast));
    assert_eq!(d.effect, Some(Strictness::Stricter));
}

#[test]
fn what_does_not_read_is_a_problem() {
    let l = stairs();
    let c = l
        .diff(
            "stairs.tuml",
            "Model Stairs, version 1.\n\nA Step has:\n  - tread: Bild\n",
        )
        .unwrap();
    assert!(!c.reads && c.page.is_none() && c.changes.is_empty());
    assert_eq!(c.problems[0].location.as_ref().unwrap().line, 4);
    let bad = "Patch for Stairs, version 1.\n\nRemove Stepp.\n";
    let c = l.diff_patch("stairs.tuml", bad, false).unwrap();
    assert!(!c.reads);
    assert_eq!(c.problems.len(), 1, "{:?}", c.problems);
    let typo = "Patch for Stairs, version 1.\n\nAdd:\n  Rule \"flat\" for a Step:\n    the risr is at most 15.\n";
    assert!(!l.diff_patch("stairs.tuml", typo, false).unwrap().reads);
    let c = l.diff_patch("stairs.tuml", typo, true).unwrap();
    assert!(c.reads && c.corrections.len() == 1, "{c:?}");
}

#[test]
fn only_words_for_people() {
    let text = read("bindings/changes/stairs.tuml");
    let c = |from: &str, to: &str| {
        let new = text.replacen(from, to, 1);
        assert_ne!(new, text);
        let c = stairs().diff("stairs.tuml", &new).unwrap();
        assert_eq!(c.changes.len(), 1, "{from}: {:#?}", c.changes);
        c.changes[0].clone()
    };
    assert!(c("with the whole foot", "with all of it").wording);
    assert!(
        c(
            "  - finish: Finish",
            "  - finish, also called surface: Finish"
        )
        .wording
    );
    assert!(!c("the tread is at least 28", "the tread is at least 29").wording);
}

/// Rights, actors, preferences and readings are elements too: before
/// 2026-12-27 the review said nothing of them.
#[test]
fn rights_and_actors_are_told() {
    let text = read("model/fixtures/workspaces.tuml");
    let new = text.replacen(
        "may create, change and delete a Project",
        "may create and change a Project",
        1,
    );
    assert_ne!(new, text);
    let c = library(&[("workspaces.tuml", text)])
        .diff("workspaces.tuml", &new)
        .unwrap();
    assert_eq!(c.changes.len(), 1, "{:#?}", c.changes);
    let right = &c.changes[0];
    assert_eq!(right.kind, ElementKind::Right);
    assert_eq!(right.hazards[0].stake, Stake::Safety);
    assert_eq!(said(&right.differences[0]), "actions: delete -> nothing");
}

/// Nothing the metamodel gives an element changes in silence: every property
/// that differs between the two models of a session is in a difference.
#[test]
fn every_property_that_changes_is_told() {
    let ws = Workspace::on_disk();
    let (mut told, mut pairs) = (0, 0);
    for s in std::fs::read_dir(format!("{ROOT}/model/sessions")).unwrap() {
        let dir = s.unwrap().path();
        let (old, new) = (dir.join("before.tuml"), dir.join("result.tuml"));
        if !new.exists() || !old.exists() {
            continue;
        }
        let model = |p: &Path| ws.model(p.to_str().unwrap()).unwrap();
        let text = std::fs::read_to_string(&new).unwrap();
        let used = ws.used(new.to_str().unwrap(), &text).unwrap();
        for (a, b) in [(&old, &new), (&new, &old)] {
            let (a, b) = (model(a), model(b));
            let c = qed_review::compare(&a, &b).unwrap();
            let all = qed_review::differences(&c, &used).unwrap();
            pairs += 1;
            for x in merging::altered(&c.followed, &b).unwrap() {
                let property = match (x.class.as_str(), x.property.as_str()) {
                    ("Attribute", "kind" | "namedKind" | "format") => "type",
                    ("Attribute", "defaultLength") => "length",
                    // The states say which one is initial.
                    ("StateMachine", "initial") => continue,
                    (_, p) => p,
                };
                let mut of = c.items.iter().zip(&all).filter(|(i, _)| {
                    let e = i.element();
                    e.id == x.element
                });
                assert!(
                    of.any(|(_, d)| d.iter().any(|d| d.property == property)),
                    "{}: {} of {} is not told",
                    dir.display(),
                    x.property,
                    x.element
                );
                told += 1;
            }
        }
    }
    assert!(
        pairs > 200 && told > 100,
        "{told} properties, {pairs} pairs"
    );
}

/// An attribute that becomes a computed value keeps its name, and two models
/// may have nothing in common: both are told, and end nothing.
#[test]
fn anything_compares_with_anything() {
    let old = "Model Rooms, version 1.\n\nA Room has:\n  - width: integer from 1 to 9\n  - area: integer from 1 to 99\n";
    let new = "Model Rooms, version 1.\n\nA Room has:\n  - width: integer from 1 to 9\n\nThe area of a Room is the width times 3.\n";
    let c = library(&[("rooms.tuml", old.into())])
        .diff("rooms.tuml", new)
        .unwrap();
    assert!(!c.changes.is_empty(), "{c:#?}");
    assert!(c.changes.iter().all(|c| !c.differences.is_empty()));
    let ws = Workspace::on_disk();
    let mut models = Vec::new();
    for d in ["model/domain", "model/fixtures", "model/fixtures/gate"] {
        let files = std::fs::read_dir(format!("{ROOT}/{d}")).unwrap();
        let mut files: Vec<_> = files.map(|f| f.unwrap().path()).collect();
        files.sort();
        for f in files
            .iter()
            .filter(|f| f.extension().is_some_and(|e| e == "tuml"))
        {
            models.push(ws.model(f.to_str().unwrap()).unwrap());
        }
    }
    for pair in models.windows(2) {
        for (a, b) in [(&pair[0], &pair[1]), (&pair[1], &pair[0])] {
            let c = qed_review::compare(a, b).unwrap();
            let hazards = qed_review::risk::hazards(&c);
            let all = qed_review::data(&c, &hazards, &[]).unwrap();
            assert!(all.len() == c.items.len() && !all.is_empty());
        }
    }
}
