//! Contained objects and their kinds: the kind test (`the elevation is a
//! ListedElevation`), reads of a kind's attributes where a test shows the
//! kind, and the canonical text of both
//! (`docs/research/contained-objects-and-unions.md`).

use tuml::ir::{Expr, Model};
use tuml::tuml as text;

const MODEL: &str = "Model Projects, version 1.

A Project has:
  - code: identifier
  - settings: Settings
  - pin: optional PinPoint
  - elevation: Elevation

A Settings has:
  - level: integer from 0 to 9, initially 3

A PinPoint has:
  - latitude: integer from negative 90 to 90

An Elevation is abstract.

An AutoElevation is a kind of Elevation.

A ListedElevation is a kind of Elevation and has:
  - heights: list of at most 8 integer from 0 to 9000
  - top: integer from 0 to 9000, initially 0

";

fn with(rule: &str) -> String {
    format!("{MODEL}Rule \"r\" for a Project:\n  {rule}\n")
}

fn parsed(rule: &str) -> Model {
    text::parse(&with(rule)).unwrap_or_else(|e| panic!("{rule}: {e}"))
}

fn refused(rule: &str) -> String {
    match text::parse(&with(rule)) {
        Ok(_) => panic!("accepted: {rule}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_kind_test_is_an_expression_of_the_ir() {
    let m = parsed("the elevation is a ListedElevation.");
    let e = &m.classes[0].invariants[0].expr;
    assert!(
        matches!(e, Expr::KindTest { kind, value } if kind == "ListedElevation"
            && matches!(value.as_ref(), Expr::AttrRef { attr } if attr == "Project.elevation")),
        "{e:?}"
    );
    // `is an` before a vowel, and the canonical text keeps it.
    let m = parsed("not (the elevation is an AutoElevation).");
    let printed = text::print(&m).unwrap();
    assert!(
        printed.contains("not (the elevation is an AutoElevation)"),
        "{printed}"
    );
    assert_eq!(text::parse(&printed).unwrap(), m);
}

#[test]
fn a_kind_attribute_is_read_where_a_test_shows_the_kind() {
    for rule in [
        "the elevation is a ListedElevation and the top of the elevation is at most 8000.",
        "not (the elevation is a ListedElevation) or for each height of the heights of the elevation, the height is at most 8000.",
        "8000 is at least (the top of the elevation if the elevation is a ListedElevation, otherwise 0).",
        "the level of the settings is at least 1.",
        "the pin is absent or the latitude of the pin is at least 0.",
    ] {
        parsed(rule);
    }
}

#[test]
fn kind_tests_of_what_has_no_kinds_are_refused() {
    let e = refused("the settings is a ListedElevation.");
    assert!(e.contains("not a kind of Settings"), "{e}");
    let e = refused("the code is a ListedElevation.");
    assert!(e.contains("tests the kind of an object"), "{e}");
    let e = refused("the elevation is a Elevations.");
    assert!(e.contains("unknown class"), "{e}");
}
