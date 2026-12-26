//! Text formats, fewest characters and fewest values: `A RunId is text
//! written as an uppercase letter then "-" then 2 digits.`, `text of at
//! least 3 and at most 40 characters written as a RunId`, `list of at least
//! 1 and at most 20`. Read into the IR, printed back as written, and every
//! other spelling refused with the canonical one. The gate's checks are in
//! the gate fixture `model/fixtures/gate/broken-formats`.

use tuml::ir::{CharacterKind, Pattern};

const RUNS: &str = r#"Model Runs, version 1.

A RunId is text written as an uppercase letter then "-" then 2 digits.
> A run of the bench: `H-01`, `K-42`.

A Path is text written as 1 to 64 letters or digits or characters of "_.-" then any number of ("/" then 1 to 64 letters or digits or characters of "_.-").

A Grade is text written as ("S235" or "S275" or "S355") then an optional ("JR" or "J0" or "J2").

A Run has:
  - run id: text written as a RunId
  - designation: text of at least 3 and at most 40 characters
  - checksum: text of exactly 64 characters
  - folder: text of at most 200 characters written as a Path
  - grades: list of at least 1 and at most 20 text written as a Grade

State machine Life for a Run:
  - states: Planned (initial), Done (final)
  - on finish with note (text of at least 1 and at most 80 characters), Planned becomes Done
"#;

fn model(attrs: &str) -> String {
    format!(
        "Model M, version 1.\n\nA RunId is text written as an uppercase letter then \"-\" then 2 digits.\n\nA Run has:\n{attrs}\n"
    )
}

fn refused(text: &str) -> String {
    match tuml::parse(text) {
        Ok(_) => panic!("accepted:\n{text}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn formats_round_trip_as_written() {
    let m = tuml::parse(RUNS).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), RUNS);
    assert_eq!(tuml::format(RUNS).unwrap(), RUNS);
}

#[test]
fn a_format_is_a_pattern_in_the_ir() {
    let m = tuml::parse(RUNS).unwrap();
    let ids: Vec<&str> = m.formats.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["RunId", "Path", "Grade"]);
    let up = |k| Pattern::PatternCharacters {
        kinds: vec![k],
        others: None,
    };
    assert_eq!(
        m.formats[0].pattern,
        Some(Pattern::PatternSequence {
            parts: vec![
                up(CharacterKind::Uppercase),
                Pattern::PatternText { text: "-".into() },
                Pattern::PatternRepeat {
                    pattern: Box::new(up(CharacterKind::Digit)),
                    minimum: 2,
                    maximum: Some(2),
                },
            ]
        })
    );
    assert_eq!(
        m.formats[0].description.as_deref(),
        Some("A run of the bench: `H-01`, `K-42`.")
    );
}

#[test]
fn lengths_formats_and_list_sizes_reach_the_ir() {
    let m = tuml::parse(RUNS).unwrap();
    let attr = |id: &str| {
        m.classes[0]
            .attrs
            .iter()
            .find(|a| a.id == format!("Run.{id}"))
            .unwrap()
    };
    let run = attr("runId");
    assert_eq!(run.format.as_deref(), Some("RunId"));
    let d = attr("designation");
    assert_eq!((d.minimum_length, d.length), (Some(3), Some(40)));
    let c = attr("checksum");
    assert_eq!((c.minimum_length, c.length), (Some(64), Some(64)));
    let g = attr("grades");
    assert_eq!((g.multiplicity.lower, g.multiplicity.upper), (1, Some(20)));
    assert_eq!(g.format.as_deref(), Some("Grade"));
    let t = &m.classes[0].statemachine.as_ref().unwrap().transitions[0];
    let note = &t.event.params[0];
    assert_eq!((note.minimum_length, note.length), (Some(1), Some(80)));
}

#[test]
fn other_spellings_are_refused_with_the_canonical_one() {
    let e = refused(&model(
        "  - code: text of at least 4 and at most 4 characters",
    ));
    assert!(e.contains("exactly 4"), "{e}");
    let e = refused(&model("  - tags: list of at least 1 text"));
    assert!(e.contains("one or more"), "{e}");
    let e = refused(&model("  - tags: list of at most 1 text"));
    assert!(e.contains("optional"), "{e}");
    let e = refused(&model("  - run: text written as a Missing"));
    assert!(e.contains("Missing"), "{e}");
}

#[test]
fn patterns_never_mix_then_and_or() {
    let e =
        refused("Model M, version 1.\n\nA Code is text written as (\"A\" then \"B\" or \"C\").\n");
    assert!(e.contains("parentheses") || e.contains("or"), "{e}");
    let e = refused("Model M, version 1.\n\nA Code is text written as \"A\" or \"B\".\n");
    assert!(e.contains("parentheses") || e.contains("or"), "{e}");
}

#[test]
fn a_count_before_characters_is_required() {
    let e = refused("Model M, version 1.\n\nA Code is text written as digits.\n");
    assert!(!e.is_empty());
}

#[test]
fn characters_come_last_among_alternatives() {
    let ok = "Model M, version 1.\n\nA Mark is text written as (\"-\" or a digit or letter).\n";
    assert_eq!(tuml::format(ok).unwrap(), ok);
    let e = refused("Model M, version 1.\n\nA Mark is text written as (a digit or \"-\").\n");
    assert!(e.contains("come last"), "{e}");
    let e = refused(
        "Model M, version 1.\n\nA Mark is text written as (a character of \"_\" or \"-\").\n",
    );
    assert!(e.contains("come last"), "{e}");
}
