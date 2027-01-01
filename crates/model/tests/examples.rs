//! Examples (step 65k): how they are read and refused, changed by patches and
//! by renaming what they are of. The gate runs them
//! (`lean/Qed/Gate/Examples.lean`, `model/fixtures/gate/examples.tuml`).

use tuml::ir::Expr;

const GAUGE: &str = "Model Gauges, version 1.\n\nA RunId is text written as an uppercase letter then \"-\" then 2 digits.\n\nOperation half with raw (integer from 0 to 100) and least (integer from 0 to 9) gives integer from 0 to 50 or refuses:\n  - refuses if the raw is less than the least\n  - 1 otherwise\n\nOperation median with values (list of at most 5 integer from 0 to 100) gives integer from 0 to 100.\n\nRequirement \"R-1 halves\".\n> It halves.\n";

const OPERATION: &str = "\nExamples of half, checking \"R-1 halves\":\n> Around the least.\n  - with 9 as the raw and 9 as the least, it gives 1\n  - with 2 as the raw and 3 as the least, it refuses\n    > Less than the least.\n";

const LIST: &str = "\nExamples of median:\n  - with 3, 9 and 4 as the values, it gives 4\n  - with 3 and 4 as the values, it gives 3\n  - with 3 as the values, it gives 3\n";

const KIND: &str = "\nExamples of a RunId:\n  - \"H-01\" is one\n  - \"h-01\" is not one\n";

fn model(examples: &str) -> String {
    format!("{GAUGE}{examples}")
}

#[test]
fn examples_are_printed_as_they_were_read() {
    let text = model(&format!("{OPERATION}{LIST}{KIND}"));
    let m = tuml::parse(&text).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), text);
    let ids: Vec<&str> = m.examples.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["examples.half", "examples.median", "examples.RunId"]);
    let half = &m.examples[0];
    assert_eq!(half.checking, ["requirement.R-1 halves"]);
    assert_eq!(half.examples[0].answer, Some(Expr::IntLit { value: 1 }));
    assert!(half.examples[1].refused && half.examples[1].answer.is_none());
    let items = |i: usize| m.examples[1].examples[i].args[0].items.len();
    assert_eq!((items(0), items(1), items(2)), (3, 2, 1));
    let run = &m.examples[2];
    assert_eq!(
        (run.format.as_deref(), &run.operation),
        (Some("RunId"), &None)
    );
    assert!(!run.examples[0].refused && run.examples[1].refused);
}

/// The values are kept in the order of the parameters, whatever the order in
/// which they are written.
#[test]
fn values_follow_the_order_of_the_parameters() {
    let other = OPERATION.replace(
        "9 as the raw and 9 as the least",
        "9 as the least and 8 as the raw",
    );
    let m = tuml::parse(&model(&other)).unwrap();
    let names: Vec<&str> = m.examples[0].examples[0]
        .args
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["raw", "least"]);
}

#[test]
fn what_examples_cannot_say_is_refused_where_it_is_written() {
    for (written, from, to, said) in [
        (
            OPERATION,
            "\"R-1 halves\":",
            "\"R-2\":",
            "which does not exist",
        ),
        (
            OPERATION,
            "of half",
            "of halve",
            "there is no operation \"halve\"",
        ),
        (
            OPERATION,
            "9 as the raw and ",
            "",
            "gives no value to the raw",
        ),
        (
            OPERATION,
            "9 as the raw",
            "9 as the row",
            "has no parameter \"row\"",
        ),
        (
            OPERATION,
            "9 as the least",
            "9 as the raw",
            "is given twice",
        ),
        (
            OPERATION,
            "with 9 as",
            "with 9 and 8 as",
            "is one value, not a list",
        ),
        (
            OPERATION,
            "9 as the raw",
            "(1 plus 1) as the raw",
            "values as they are",
        ),
        (
            OPERATION,
            "with 9 as the raw and 9 as the least, it gives 1",
            "\"x\" is one",
            "an example of an operation says what it gives",
        ),
        (
            KIND,
            "a RunId",
            "a RunIdea",
            "there is no kind of text RunIdea",
        ),
        (
            KIND,
            "\"H-01\" is one",
            "it gives 1",
            "an example of a kind of text is a text",
        ),
    ] {
        assert!(written.contains(from), "{from}");
        let e = tuml::parse(&model(&written.replacen(from, to, 1))).unwrap_err();
        assert!(e.to_string().contains(said), "{to}: {e}");
    }
    let twice = tuml::parse(&model(&format!("{KIND}{KIND}"))).unwrap_err();
    assert!(twice.to_string().contains("already declared"), "{twice}");
}

/// An operation of a class reads an object, which an example does not have.
#[test]
fn examples_of_an_operation_of_a_class_are_refused() {
    let text = "Model Tanks, version 1.\n\nA Tank has:\n  - level: integer from 0 to 9\n\nOperation room for a Tank gives integer from 0 to 9:\n  - 9 minus the level otherwise\n\nExamples of room:\n  - it gives 9\n";
    let e = tuml::parse(text).unwrap_err().to_string();
    assert!(e.contains("write a scenario of its class"), "{e}");
}

fn indented(s: &str) -> String {
    let lines = s.trim().lines();
    lines.map(|l| format!("  {l}\n")).collect()
}

#[test]
fn patches_add_replace_and_remove_examples() {
    let apply = |text: &str, patch: &str| {
        let patch = format!("Patch for Gauges, version 1.\n\n{patch}");
        tuml::apply_all_with(text, &patch, &[]).map(|(m, _)| tuml::print(&m).unwrap())
    };
    for (written, from, to, remove) in [
        (OPERATION, "Around", "Near", "Remove examples of half.\n"),
        (KIND, "h-01", "h-02", "Remove examples of a RunId.\n"),
    ] {
        let add = format!("Add:\n{}", indented(written));
        let added = apply(GAUGE, &add).unwrap();
        assert_eq!(added, model(written));
        let other = written.replace(from, to);
        let replaced = apply(&added, &format!("Replace:\n{}", indented(&other))).unwrap();
        assert_eq!(replaced, model(&other));
        assert_eq!(apply(&added, remove).unwrap(), GAUGE);
        assert!(apply(&added, &add).is_err());
        assert!(apply(GAUGE, remove).is_err());
        assert!(apply(GAUGE, &format!("Replace:\n{}", indented(written))).is_err());
    }
}

/// The values of a parameter with decimals are whole numbers for the gate, as
/// the parameter is.
#[test]
fn decimals_are_lowered_with_the_operation() {
    let text = "Model Walls, version 1.\n\nOperation half with width (measure in metres with 2 decimals from 0 to 9) gives measure in metres with 2 decimals from 0 to 9.\n\nExamples of half:\n  - with 2.5 as the width, it gives 1.25\n";
    let m = tuml::lowering::lower(&tuml::parse(text).unwrap());
    let e = &m.examples[0].examples[0];
    assert_eq!(e.args[0].items, [Expr::IntLit { value: 250 }]);
    assert_eq!(e.answer, Some(Expr::IntLit { value: 125 }));
}
