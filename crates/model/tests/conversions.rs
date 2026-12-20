//! Parameters with decimals and conversions between units (step 49): an
//! event's or operation's parameter written `measure in metres with 2
//! decimals` is lowered like an attribute, and `the width in millimetres`
//! converts a measure exactly, by a whole factor the resolver computes and
//! the unit gate checks (`model/fixtures/gate/broken-convert`).

use tuml::ir::Expr;
use tuml::lowering;

const ROOMS: &str = "Model Rooms, version 1.

Operation half with length (measure in metres with 2 decimals from 0 to 30) gives measure in metres with 2 decimals from 0 to 30:
  - 0 if the length is less than 0.02
  - the length minus 0.01 otherwise

A Room has:
  - width: measure in metres with 2 decimals from 0.6 to 30, initially 2.4
  - gap: measure in millimetres from 0 to 50000, initially 900
  - share: measure in metres with 2 decimals from 0 to 30, initially 0

Rule \"wide enough\" for a Room:
  the width in millimetres is at least the gap.

State machine Life for a Room:
  - states: Open (initial), Done (final)
  - on resize with new width (measure in metres with 2 decimals from 0.6 to 30), Open becomes Open if the new width is at least 0.75, then set the width to the new width
  - on widen with extra (measure in metres with 1 decimals from 0 to 5), Open becomes Open if the width plus the extra in centimetres is at most 30, then set the width to the width plus the extra in centimetres
  - on split, Open becomes Open, then set the share to the result of half with (1.5)
  - on close, Open becomes Done if the gap is less than the width in millimetres
";

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

#[test]
fn parameters_with_decimals_and_conversions_round_trip() {
    let m = tuml::parse(ROOMS).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), ROOMS);
    let sm = m.classes[0].statemachine.as_ref().unwrap();
    let p = &sm.transitions[0].event.params[0];
    assert_eq!(p.decimals, Some(2));
    let r = p.range.as_ref().unwrap();
    assert_eq!((r.min, r.max), (60, 3000));
    let Expr::Binary { lhs, .. } = &m.classes[0].invariants[0].expr else {
        panic!("a comparison")
    };
    let Expr::Convert { unit, factor, .. } = lhs.as_ref() else {
        panic!("a conversion: {lhs:?}")
    };
    // A hundredth of a metre is 10 millimetres.
    assert_eq!((unit.name.as_str(), *factor), ("millimetres", 10));
}

#[test]
fn lowering_scales_parameters_arguments_and_results() {
    let m = lowering::for_gate(&tuml::parse(ROOMS).unwrap());
    let sm = m.classes[0].statemachine.as_ref().unwrap();
    let p = &sm.transitions[0].event.params[0];
    let u = p.unit.as_ref().unwrap();
    assert_eq!((u.numerator, u.denominator), (1, 100));
    // `the new width is at least 0.75`: 75 hundredths.
    assert!(json(&sm.transitions[0].guard).contains("{\"IntLit\":{\"value\":75}}"));
    // `half with (1.5)`: the argument in hundredths.
    assert!(json(&sm.transitions[2].calls).contains("{\"IntLit\":{\"value\":150}}"));
    // The operation's results and conditions, in hundredths.
    let half = json(&m.operations[0]);
    assert!(half.contains("{\"IntLit\":{\"value\":2}}"), "{half}");
    assert!(half.contains("{\"IntLit\":{\"value\":1}}"), "{half}");
    // The generators read a conversion as a multiplication by its factor.
    let lowered = json(&lowering::lower(&tuml::parse(ROOMS).unwrap()));
    assert!(!lowered.contains("Convert"));
}

#[test]
fn inexact_or_meaningless_conversions_are_refused() {
    for (to, why) in [
        (
            "the gap in metres is at least 1",
            "not a whole number of metres",
        ),
        (
            "the width in seconds is at least 1",
            "measure different quantities",
        ),
        ("5 in millimetres is at least the gap", "only a measure"),
        // Not a unit: read as a name.
        (
            "the width in parsecs is at least 1",
            "no attribute \"width in parsecs\"",
        ),
    ] {
        let text = ROOMS.replace(
            "the width in millimetres is at least the gap.",
            &format!("{to}."),
        );
        let e = tuml::parse(&text).unwrap_err().to_string();
        assert!(e.contains(why), "{to}: {e}");
    }
}

#[test]
fn parameter_values_finer_than_their_resolution_are_refused() {
    let text = ROOMS.replace(
        "(measure in metres with 2 decimals from 0.6 to 30), Open",
        "(measure in metres with 2 decimals from 0.605 to 30), Open",
    );
    let e = tuml::parse(&text).unwrap_err().to_string();
    assert!(e.contains("2 decimals"), "{e}");
}

const SCHOOL: &str = "Model School, version 1.

A Classroom has:
  - pupils: integer from 0 to 40
  - floor: measure in square metres with 2 decimals from 0 to 500

Rule \"room for every pupil\" for a Classroom:
  the floor is at least the pupils times 1.8 square metres.

Rule \"big enough\" for a Classroom:
  the floor is at least 9 square metres.

Rule \"room for a teacher\" for a Classroom:
  the floor is at least 6 square metres plus the pupils times 1.8 square metres.
";

#[test]
fn a_number_with_its_unit_is_a_conversion_by_one() {
    let m = tuml::parse(SCHOOL).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), SCHOOL);
    let rule = json(&m.classes[0].invariants[0].expr);
    assert!(
        rule.contains("\"factor\":1") && rule.contains("{\"DecimalLit\":{\"value\":\"1.8\"}}"),
        "{rule}"
    );
    assert!(rule.contains("\"name\":\"square metres\""), "{rule}");
}

#[test]
fn a_number_with_its_unit_is_placed_at_the_resolution() {
    let m = lowering::for_gate(&tuml::parse(SCHOOL).unwrap());
    // `the pupils times 1.8 square metres`: 180 hundredths of a square
    // metre, in a unit of that size, named as written.
    let rule = json(&m.classes[0].invariants[0].expr);
    assert!(rule.contains("{\"IntLit\":{\"value\":180}}"), "{rule}");
    assert!(rule.contains("\"denominator\":100"), "{rule}");
    assert!(rule.contains("\"name\":\"square metres\""), "{rule}");
    let big = json(&m.classes[0].invariants[1].expr);
    assert!(big.contains("{\"IntLit\":{\"value\":900}}"), "{big}");
    // A sum of numbers with units: each placed.
    let teacher = json(&m.classes[0].invariants[2].expr);
    assert!(
        teacher.contains("{\"IntLit\":{\"value\":600}}"),
        "{teacher}"
    );
    assert!(
        teacher.contains("{\"IntLit\":{\"value\":180}}"),
        "{teacher}"
    );
    // The generators read the number alone.
    let lowered = json(&lowering::lower(&tuml::parse(SCHOOL).unwrap()).classes[0].invariants);
    assert!(!lowered.contains("Convert"), "{lowered}");
    assert!(!lowered.contains("{\"IntLit\":{\"value\":1}}"), "{lowered}");
}

#[test]
fn a_plain_number_after_a_number_is_not_a_unit() {
    // Words that do not name a unit stay outside the number.
    let m = tuml::parse(
        "Model Shelf, version 1.\n\nA Shelf has:\n  - books: integer from 0 to 40\n\nRule \"few\" for a Shelf:\n  the books is at most 3 times 4.\n",
    )
    .unwrap();
    assert!(!json(&m).contains("Convert"));
}
