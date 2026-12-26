//! Questions asked of the models of the repository, with their answers
//! (`tests/questions.txt`): each answer is the one recorded, reads back by
//! its grammar as the same answer, and the question's canonical form gives
//! the same answer again. `QED_BLESS=1` records them. Needs the Lean gate
//! for the questions with a condition; skipped without it.

mod common;

use common::{ask, gate, repository, subject};

const TABLE: &str = include_str!("questions.txt");

/// The models of the table, each with its questions and their answers.
fn table() -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in TABLE.lines() {
        if let Some(model) = line.strip_prefix("# ") {
            out.push((model.to_string(), Vec::new()));
        } else if let Some(q) = line.strip_prefix("? ") {
            let questions = &mut out.last_mut().expect("a model first").1;
            questions.push((q.to_string(), String::new()));
        } else if let Some((_, qs)) = out.last_mut()
            && let Some((_, answer)) = qs.last_mut()
        {
            answer.push_str(line);
            answer.push('\n');
        }
    }
    out
}

#[test]
fn every_question_of_the_table_has_its_answer() {
    if gate().is_none() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let mut written = String::new();
    let (mut count, mut wrong) = (0, Vec::new());
    for (model, questions) in table() {
        written += &format!("# {model}\n");
        let s = subject(&model);
        for (q, expected) in questions {
            let (given, answer) = ask(&s, &q);
            count += 1;
            if let Some(a) = answer {
                let text = qed_ask::text(&a.answer).unwrap();
                let back = qed_ask::read_answer(&text)
                    .unwrap_or_else(|e| panic!("{q}: {e}, reading back\n{text}"));
                assert_eq!(back, a.answer, "{q}: read back from\n{text}");
                // Asked in its canonical form, it is not said again.
                let (_, again) = ask(&s, &a.question);
                let again = again.unwrap_or_else(|| panic!("{} is refused", a.question));
                assert_eq!(again.question, a.question);
                assert!(again.corrections.is_empty() && again.answer.question.is_none());
                assert_eq!(again.answer.findings, a.answer.findings, "{q}");
            }
            // An empty line ends an answer in the table.
            written += &format!("? {q}\n{given}\n");
            if given.trim_end() != expected.trim_end() {
                wrong.push(format!(
                    "{model}: {q}\n--- recorded\n{expected}--- given\n{given}"
                ));
            }
        }
    }
    if std::env::var("QED_BLESS").is_ok() {
        std::fs::write(repository().join("crates/ask/tests/questions.txt"), written).unwrap();
        return;
    }
    assert!(count >= 40, "{count} questions");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
