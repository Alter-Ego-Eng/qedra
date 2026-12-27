//! Tolerant reading (roadmap 27d): phrases people and LLMs write for the
//! language's own (`must be`, a missing `is`) are rewritten
//! to the one canonical spelling by machine-applicable fixes, reported, and
//! kept only when the line then reads and its names resolve. The grammar
//! itself stays strict: each tolerated sentence must give exactly the model
//! of its canonical sentence.

use tuml::fix;

const HEAD: &str = "Model Tank, version 1.\n\nA Tank has:\n  - level: integer from 0 to 100, initially 0\n  - limit: integer from 0 to 100, initially 50\n  - label: text of at most 20 characters, initially \"x\"\n\n";

fn rule(condition: &str) -> String {
    format!("{HEAD}Rule \"r\" for a Tank:\n  {condition}.\n")
}

/// (as written, canonical)
const CASES: &[(&str, &str)] = &[
    ("the level at most 90", "the level is at most 90"),
    ("its level is at most 90", "the level is at most 90"),
    ("level is at most 90", "the level is at most 90"),
    ("the level equals 90", "the level is equal to 90"),
    (
        "the level is greater than or equal to 10",
        "the level is at least 10",
    ),
    (
        "the level is less than or equal to 90",
        "the level is at most 90",
    ),
    ("the level is not 90", "the level is not equal to 90"),
    ("the level is 90", "the level is equal to 90"),
    ("the level is more than 10", "the level is greater than 10"),
    ("the level must be at most 90", "the level is at most 90"),
    (
        "the level is lower than the limit",
        "the level is less than the limit",
    ),
    ("the level must not be 90", "the level is not equal to 90"),
    (
        "its level equals the limit and its level at least 10",
        "the level is equal to the limit and the level is at least 10",
    ),
    (
        "the level does not exceed the limit",
        "the level is at most the limit",
    ),
    ("the level is not greater than 5", "the level is at most 5"),
    (
        "its level must not be greater than the limit",
        "the level is at most the limit",
    ),
    (
        "the label equals \"its level equals 9\"",
        "the label is equal to \"its level equals 9\"",
    ),
];

#[test]
fn each_tolerated_sentence_gives_the_canonical_model() {
    for (written, canonical) in CASES {
        // A sentence of accepted phrases reads as it is (step 29c); the
        // others are fixed, and a fix stops once the line reads.
        let reads = tuml::parse(&rule(written)).is_ok();
        let (fixed, applied) = fix::auto_model(&rule(written));
        assert!(
            reads != !applied.is_empty(),
            "{written:?}: reads {reads}, fixed {applied:?}"
        );
        assert_eq!(
            tuml::parse(&fixed).unwrap(),
            tuml::parse(&rule(canonical)).unwrap(),
            "{written:?}"
        );
    }
}

#[test]
fn rewrites_are_reported() {
    let (_, applied) = fix::auto_model(&rule("its level must not be greater than the limit"));
    let titles: Vec<&str> = applied.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(
        titles,
        // `its` reads as it is (step 29e); `is not greater than` is accepted.
        ["write \"must not be\" as \"is not\""]
    );
}

#[test]
fn what_is_not_tolerated_stays_an_error() {
    // `Open` is no value of the level: no rewrite makes the line read.
    let text = rule("the level is Open");
    let (fixed, applied) = fix::auto_model(&text);
    assert!(applied.is_empty(), "{applied:?}");
    assert_eq!(fixed, text);
}

#[test]
fn a_repair_that_changes_the_meaning_is_not_applied() {
    // Inserting "contains" made `the level at most contains 90` read, with
    // `level at most` naming nothing: never applied without a question.
    let (fixed, _) = fix::auto_model(&rule("the level at most 90"));
    assert!(!fixed.contains("contains"), "{fixed}");
}

#[test]
fn correct_models_are_never_rewritten() {
    for dir in ["model/domain", "model/self", "model/fixtures/gate"] {
        let path = format!("{}/../../{dir}", env!("CARGO_MANIFEST_DIR"));
        for entry in std::fs::read_dir(path).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().is_none_or(|e| e != "tuml") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            if tuml::parse(&text).is_err() {
                continue;
            }
            let (fixed, applied) = fix::auto_model(&text);
            assert!(applied.is_empty(), "{}: {applied:?}", p.display());
            assert_eq!(fixed, text);
        }
    }
}

#[test]
fn patches_from_an_llm_are_normalised() {
    let model = rule("the level is at most 90");
    let patch = "Patch for Tank, version 1.\n\nAdd:\n  Rule \"under the limit\" for a Tank:\n    its level does not exceed the limit.\n";
    // `its` and an accepted phrase read as written (step 29): nothing to fix.
    let (fixed, applied) = fix::auto_patch(&model, patch);
    assert!(applied.is_empty(), "{applied:?}");
    assert_eq!(fixed, patch);
    // A phrase that needs its context is still fixed.
    let patch = patch.replace("does not exceed", "must be at most");
    let (fixed, applied) = fix::auto_patch(&model, &patch);
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert!(
        fixed.contains("    its level is at most the limit.\n"),
        "{fixed}"
    );
    assert!(tuml::apply(&model, &fixed).is_ok());
}

#[test]
fn the_guide_lists_every_tolerated_phrase() {
    let guide = include_str!("../../../docs/guide/language.md");
    let rows: Vec<String> = fix::TOLERATED
        .iter()
        .map(|(w, c, a)| format!("| `{w}` | `{c}` | {} |", if *a { "yes" } else { "no" }))
        .collect();
    let table: Vec<&str> = guide
        .lines()
        .skip_while(|l| *l != "| Written | Canonical | Accepted |")
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .collect();
    assert_eq!(table, rows, "update the table in docs/guide/language.md");
}

/// A line that reads in no way is given up after a bounded number of tries:
/// each reads the whole text, and thirty phrases have thousands of ways.
#[test]
fn a_line_beyond_repair_is_given_up() {
    let long = vec!["its level must not be more than 9"; 30].join(" ) and ");
    let (fixed, applied) = fix::auto_model(&rule(&long));
    assert!(tuml::parse(&fixed).is_err(), "{applied:?}");
}
