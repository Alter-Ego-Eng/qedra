//! `evaluate` of the library: the model is checked once, whatever is asked.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use qed_core::library::{FailureKind, Library, Operations, Outcome, Verdict, settings};
use qed_core::{Gate, Limit, Question, Workspace};

const MODEL: &str = "Model Box, version 1.\n\nA Box has:\n  - width: integer from 0 to 9\n\nRule \"narrow\" for a Box:\n  the width is at most 5.\n";

/// A gate that counts what it is asked, and finds nothing.
struct Counting(AtomicUsize);

impl Gate for Counting {
    fn name(&self) -> String {
        "counting".into()
    }
    fn ask(&self, _: Question, _: &str, _: Option<&Limit>) -> qed_core::Result<String> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok("[]".into())
    }
}

fn facts(width: usize) -> String {
    format!(r#"[{{"class": "Box", "name": "b", "values": {{"width": {width}}}}}]"#)
}

#[test]
fn a_model_is_checked_once_for_every_call() {
    let gate = Arc::new(Counting(AtomicUsize::new(0)));
    let texts = Workspace::new([("box.tuml", MODEL)]);
    let library = Library::with_gate(texts, Some(gate.clone()), settings()).unwrap();
    for width in 0..10 {
        let e = library
            .evaluate("box.tuml", &facts(width), false, false)
            .unwrap();
        assert_eq!(e.verdict, Verdict::Passes);
        let expected = if width <= 5 {
            Outcome::Holds
        } else {
            Outcome::Fails
        };
        assert_eq!(e.judgements[0].outcome, expected);
    }
    assert_eq!(gate.0.load(Ordering::Relaxed), 1);
}

#[test]
fn what_is_no_fact_or_no_model_is_misuse() {
    let mut settings = settings();
    settings.gateless = true;
    let texts = Workspace::new([("box.tuml", MODEL), ("bad.tuml", "Model")]);
    let library = Library::open(texts, settings).unwrap();
    let ask = |file: &str, facts: &str| library.evaluate(file, facts, false, false);
    assert_eq!(ask("box.tuml", "{}").unwrap_err().kind, FailureKind::Misuse);
    assert_eq!(ask("no.tuml", "[]").unwrap_err().kind, FailureKind::Misuse);
    let bad = ask("bad.tuml", "[]").unwrap();
    assert_eq!(
        (bad.verdict, bad.problems.is_empty()),
        (Verdict::Fails, false)
    );
    // Without a gate there are answers, and no verdict.
    let e = ask("box.tuml", &facts(3)).unwrap();
    assert_eq!((e.verdict, e.judgements.len()), (Verdict::NotChecked, 1));
}
