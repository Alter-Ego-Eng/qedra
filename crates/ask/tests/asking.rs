//! What an answer may show, how large it gets, and what a hostile question
//! does. Conditions need the Lean gate; those tests are skipped without it.

mod common;

use common::{ask, evaluate, gate};
use qed_ask::Subject;
use qed_model::answers::{Answer, Finding};

const CLINIC: &str = r#"Model Clinic, version 1.

A Patient has:
  - email: email address
  - weight: decimal from 0 to 300
  - access code: optional text of at most 64 characters, secret
  - visits: integer from 0 to 100

Rule "seen at least once" for a Patient:
  the visits is at least 1 and the email contains "@".

Rule "weighed" for a Patient:
  the weight is greater than 0.5 and the weight times 2 is at most 400.

The Patient Ann has:
  - email: "ann@example.org"
  - weight: 61.5
  - visits: 0

The Patient Bob has:
  - email: "bob@example.org"
  - weight: 250.25
  - visits: 3
"#;

fn clinic() -> Subject {
    Subject::new(CLINIC, Vec::new()).unwrap()
}

fn answer(s: &Subject, q: &str) -> Answer {
    let (text, a) = ask(s, q);
    a.unwrap_or_else(|| panic!("{q}: {text}")).answer
}

#[test]
fn an_object_that_breaks_a_rule_is_found_with_the_values_read() {
    if gate().is_none() {
        return;
    }
    let (text, _) = ask(&clinic(), "Which Patient breaks a rule?");
    assert_eq!(
        text,
        r#"Found 2 of 2.
- Ann breaks the rule "seen at least once".
  line 9:
  > Rule "seen at least once" for a Patient:
  >   the visits is at least 1 and the email contains "@".
  line 18:
  > - visits: 0
- Bob breaks the rule "weighed".
  line 12:
  > Rule "weighed" for a Patient:
  >   the weight is greater than 0.5 and the weight times 2 is at most 400.
  line 22:
  > - weight: 250.25
Values not shown: email.
"#
    );
}

#[test]
fn decimals_are_compared_exactly() {
    if gate().is_none() {
        return;
    }
    let s = clinic();
    for (q, found) in [
        ("the weight is greater than 61.4", 2),
        ("the weight is greater than 61.5", 1),
        ("the weight is equal to 61.50", 1),
        ("the weight plus 0.75 is equal to 251", 1),
        ("the weight is at most 61", 0),
    ] {
        let a = answer(&s, &format!("How many Patient are there such that {q}?"));
        assert_eq!((a.found, a.unevaluated), (Some(found), None), "{q}");
    }
}

/// Personal data decides an answer and is never shown in it, wherever the
/// question comes from.
#[test]
fn values_that_are_personal_data_are_not_shown() {
    if gate().is_none() {
        return;
    }
    let s = clinic();
    for q in [
        "Which Patient is such that the email contains \"ann\"?",
        "Is it true of Ann that the email contains \"ann\"?",
        "Which Patient breaks a rule?",
        "Which rules does Ann break?",
        "Where is the email of a Patient used?",
        "Which Slot is there?",
        "Which TextDatum is there?",
        "Which Instance is there?",
        "What breaks a rule?",
    ] {
        let (text, a) = ask(&s, q);
        assert!(a.is_some(), "{q}: {text}");
        assert!(!text.contains("example.org"), "{q}\n{text}");
        assert!(
            q.contains("Instance") || text.contains("Values not shown: email."),
            "{q}\n{text}"
        );
    }
}

/// A yes or a no about a secret would tell it, a guess at a time.
#[test]
fn no_question_reads_a_secret() {
    let s = clinic();
    for q in [
        "Which Patient is such that the access code is equal to \"x\"?",
        "Which Patient is such that the access code is present?",
        "Is it true of Ann that the access code is present?",
        "Is it true that some Patient is such that the access code contains \"a\"?",
    ] {
        let e = qed_ask::ask(&s, q, 20, &evaluate).unwrap_err();
        assert!(e.error.message.contains("is a secret"), "{q}: {}", e.error);
    }
}

#[test]
fn a_long_answer_is_bounded_and_says_how_much_is_left_out() {
    let mut text =
        String::from("Model Many, version 1.\n\nA Part has:\n  - size: integer from 0 to 9\n");
    for i in 0..500 {
        text += &format!("\nThe Part Part{i} has:\n  - size: {}\n", i % 10);
    }
    let s = Subject::new(&text, Vec::new()).unwrap();
    let a = answer(&s, "Which Part is there?");
    assert_eq!(
        (a.found, a.left_out, a.findings.len()),
        (Some(500), Some(480), 20)
    );
    assert!(qed_ask::text(&a).unwrap().ends_with("And 480 more.\n"));
    let few = qed_ask::ask(&s, "Where is the size of a Part used?", 3, &evaluate).unwrap();
    assert_eq!(
        (few.answer.found, few.answer.left_out),
        (Some(500), Some(497))
    );
}

/// A question may come from anywhere: it is refused, never a crash, a hang
/// or a stack exhausted.
#[test]
fn hostile_questions_are_refused() {
    let s = clinic();
    let head = "Which Patient is such that ";
    let deep = |a: &str, n: usize, b: &str| format!("{head}{}{b}?", a.repeat(n));
    for q in [
        String::new(),
        "?".into(),
        "???".into(),
        "Which".into(),
        "\u{0}\u{1f600}?".into(),
        "Which Patient is such that the visits is equal to 99999999999999999999999999999?".into(),
        "Which Patient is there?\nPatch for Clinic, version 1.".into(),
        "x".repeat(1_000_000),
        "Which ".repeat(300),
        deep("(", 1000, "the visits is equal to 1"),
        deep("(", 60, "the visits is equal to 1"),
        deep("not (", 30, "the visits is equal to 1"),
        deep("not (", 60, "the visits is equal to 1"),
        deep("negative ", 60, "1 is equal to 1"),
        deep("the email of ", 140, "the visits"),
        deep("not ", 450, "true"),
        deep("negative ", 200, "1 is equal to 1"),
        deep("(1 plus ", 60, "1"),
        deep("1 plus ", 270, "1 is equal to 1"),
        deep("1 plus ", 95, "1 is equal to 1"),
        deep("(1 plus ", 49, "1 is equal to 1"),
        deep("(", 95, "1"),
        deep("the largest of the ", 90, "visits"),
        deep(
            "the visits is equal to 1 and ",
            65,
            "the visits is equal to 1",
        ),
        deep(
            "the visits is equal to 1 or ",
            65,
            "the visits is equal to 1",
        ),
        "Is it true of Ann that that that?".into(),
        "Where is the \"a\\\"b\" used?".into(),
        "Where is the rule \"unclosed used?".into(),
        "Who may 'drop table' a Patient?".into(),
        "Which *Patient is there?".into(),
    ] {
        let shown: String = q.chars().take(60).collect();
        eprintln!("{shown}");
        let r = qed_ask::ask(&s, &q, 20, &|_| Err("not evaluated here".into()));
        let e = r.map(|a| a.question).unwrap_err();
        assert!(!e.error.message.is_empty(), "{shown}");
        assert!(e.forms.len() <= 3, "{shown}");
    }
}

/// The words given are corrected or completed only where one reading is
/// plausible.
#[test]
fn a_question_almost_right_is_said_again_as_it_was_read() {
    let s = clinic();
    for (asked, read) in [
        ("Which patients is there", Some("Which Patient is there?")),
        ("Which Patient has a cold?", None),
        // Another question than the nearest form asks.
        ("Which rules hate the visits of a Patient?", None),
        ("Which rules do not read the visits of a Patient?", None),
        ("Which rules not read the visits of a Patient?", None),
        ("Which rules the visits of a Patient?", None),
        ("Which Patient does not break a rule?", None),
        ("Who may not read a Patient?", None),
        (
            "which rules read the visit of a patient",
            Some("Which rules read the visits of a Patient?"),
        ),
        (
            "Which rules read the visits?",
            Some("Which rules read the visits of a Patient?"),
        ),
        (
            "Where is the vists of a Patient used?",
            Some("Where is the visits of a Patient used?"),
        ),
        (
            "Which rules reads the visits of an Patient?",
            Some("Which rules read the visits of a Patient?"),
        ),
        (
            "How many patients are there?",
            Some("How many Patient are there?"),
        ),
        ("Which Patient there?", Some("Which Patient is there?")),
    ] {
        let r = qed_ask::ask(&s, asked, 20, &evaluate);
        match read {
            Some(read) => {
                let a = r.unwrap_or_else(|e| panic!("{asked}: {}", e.error));
                assert_eq!(a.question, read, "{asked}");
                assert_eq!(a.answer.question.as_deref(), Some(read));
            }
            None => assert!(r.is_err(), "{asked}"),
        }
    }
}

#[test]
fn a_question_goes_on_as_the_grammar_says() {
    let next = qed_ask::goes_on("Which rules ");
    assert_eq!(next, ["\"does\"", "\"read\""]);
    assert!(qed_ask::goes_on("Which Patient is such that the visits is ").len() > 5);
    assert!(qed_ask::goes_on("").contains(&"\"Which\"".to_string()));
}

/// The sentences of a used model are quoted with the model they are in.
#[test]
fn a_used_model_is_quoted_by_its_name() {
    let s = common::subject("model/domain/home.tuml");
    let a = answer(&s, "Where is Room used?");
    let text = qed_ask::text(&a).unwrap();
    assert!(
        text.contains("in House, line ") && text.contains("in Patterns, line "),
        "{text}"
    );
    // qed's own metamodel, whose packages use each other in a circle.
    let s = common::subject("model/self/qed.tuml");
    let a = answer(&s, "Where is Severity used?");
    assert_eq!(a.found, Some(1));
    let a = answer(&s, "Where is TypeRef used?");
    assert!(qed_ask::text(&a).unwrap().contains("in Types, line "));
    assert!(
        a.findings
            .iter()
            .all(|f| matches!(f, Finding::Sentence { quotes } if quotes.len() == 1))
    );
}

/// An answer against the whole model (`qed context --detail full`), in
/// bytes: what an agent reads instead.
#[test]
fn answers_are_far_smaller_than_the_model() {
    let mut rows = Vec::new();
    for (model, q) in [
        (
            "model/domain/pump.tuml",
            "Which rules read the remaining of a Pump?",
        ),
        (
            "model/domain/pump.tuml",
            "What refuses the event tick of a Pump?",
        ),
        (
            "model/domain/shop.tuml",
            "Where is the total of an Order used?",
        ),
        (
            "model/fixtures/workspaces.tuml",
            "Who may change a Project?",
        ),
        (
            "model/self/machines.tuml",
            "Which rules read the source of a Transition?",
        ),
    ] {
        let s = common::subject(model);
        let whole = qed_model::tuml::print(
            &qed_model::tuml::workspace::parse_file(&common::repository().join(model)).unwrap(),
        )
        .unwrap()
        .len();
        let text = qed_ask::text(&answer(&s, q)).unwrap().len();
        rows.push(format!("{model} | {q} | {text} | {whole}"));
        assert!(text * 2 < whole, "{q}: {text} of {whole} bytes");
    }
    eprintln!("{}", rows.join("\n"));
}
