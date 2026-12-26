//! Transformations read by the library.

use qed_core::{Error, Workspace, reading};

/// Every error of a transformation is a problem of its own, at its place.
#[test]
fn every_error_of_a_transformation_is_a_problem() {
    let text = "Transformation T, version 1, from A to B.\n\nThe n of a Part 1.\n\nMake an X from a Part:\n  - name the name of the part\n  - size: 3\n";
    let ws = Workspace::new([("t.tuml", text)]);
    let Err(Error::Refused { problems, message }) = reading::read(&ws, "t.tuml") else {
        panic!("read")
    };
    let lines: Vec<i64> = problems
        .iter()
        .map(|p| p["location"]["line"].as_i64().unwrap())
        .collect();
    assert_eq!(lines, [3, 6], "{message}");
    assert_eq!(message.lines().count(), 2, "{message}");
    assert!(message.starts_with("t.tuml: line 3, column 17: expected \"is\" or \"are\""));
}
