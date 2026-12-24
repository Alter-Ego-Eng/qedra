//! Times: `moment` (an instant in UTC) and `date` (a day of the calendar),
//! compared with `is before` and `is after`. Read into the IR, printed back
//! as written, ordered in queries; the typing rules are the gate's
//! (`lean/Qed/Gate/Expressions.lean`, fixture `broken-times`).

use tuml::ir::{BinaryOp, Expr, PrimType, TypeRef};

const BOOKINGS: &str = r#"Model Bookings, version 1.

A Booking has:
> A room booked from a start to an end.
  - code: identifier
  - created: moment
  - start: moment
  - end: moment
  - day: date
  - cancelled: optional moment
  - holidays: list of at most 4 date

Rule "a booking ends after it starts" for a Booking:
  the end is after the start.

Rule "a booking is made before it starts" for a Booking:
  the created is before the start.

State machine Life for a Booking:
  - states: Held (initial), Cancelled (final)
  - on cancel with at (moment), Held becomes Cancelled if the at is before the start

Query later bookings with earliest (moment):
  each Booking such that the start is after the earliest, ordered by the start.

Query day bookings with wanted (date):
  each Booking such that the day is equal to the wanted, ordered by the created, highest first.
"#;

#[test]
fn times_round_trip_as_written() {
    let m = tuml::parse(BOOKINGS).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), BOOKINGS);
    assert_eq!(tuml::format(BOOKINGS).unwrap(), BOOKINGS);
}

#[test]
fn times_are_types_and_comparisons_in_the_ir() {
    let m = tuml::parse(BOOKINGS).unwrap();
    let ty = |name: &str| {
        m.classes[0]
            .attrs
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.r#type.clone())
            .unwrap()
    };
    let prim = |prim| TypeRef::PrimTypeRef { prim };
    assert_eq!(ty("created"), prim(PrimType::Moment));
    assert_eq!(ty("day"), prim(PrimType::Date));
    assert_eq!(ty("holidays"), prim(PrimType::Date));
    let ops: Vec<BinaryOp> = m.classes[0]
        .invariants
        .iter()
        .map(|i| match &i.expr {
            Expr::Binary { op, .. } => op.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(ops, [BinaryOp::Later, BinaryOp::Earlier]);
    let order = m.queries[0].ordering.as_ref().unwrap();
    assert_eq!(order.key.as_deref(), Some("Booking.start"));
}

#[test]
fn times_are_words_of_types_not_of_names() {
    // `date` is a type word, not a reserved one: names may hold it.
    let m = tuml::parse(
        "Model M, version 1.\n\nA Parcel has:\n  - delivery date: date\n  - moment of arrival: moment\n",
    )
    .unwrap();
    let names: Vec<&str> = m.classes[0].attrs.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["deliveryDate", "momentOfArrival"]);
}

#[test]
fn unknown_types_suggest_the_times() {
    let e = tuml::parse("Model M, version 1.\n\nA Parcel has:\n  - due: dates\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("date"), "{e}");
}
