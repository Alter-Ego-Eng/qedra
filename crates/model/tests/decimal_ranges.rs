//! Ranges of plain decimals and excluded bounds
//! (docs/research/decimal-ranges.md): one spelling for each pair of bounds,
//! the bounds kept in counts of the decimals written, and a round trip
//! through the printer.

use tuml::ir::Range;

const RATIOS: &str = "Model Ratios, version 1.

A Member has:
  - utilisation: decimal from 0 to 1.5
  - stiffness factor: decimal greater than 0 and at most 1
  - damping: decimal at least 0 and less than 0.25
  - ratio: decimal greater than negative 1 and less than 1
  - count: integer from 1 to 5
";

fn ranges(text: &str) -> Vec<Range> {
    let m = tuml::parse(text).unwrap();
    m.classes[0]
        .attrs
        .iter()
        .map(|a| a.range.clone().unwrap())
        .collect()
}

#[test]
fn the_four_spellings_round_trip() {
    let m = tuml::parse(RATIOS).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), RATIOS);
}

#[test]
fn bounds_are_counts_of_the_decimals_written() {
    let r = ranges(RATIOS);
    let fields = |r: &Range| (r.min, r.max, r.decimals, r.min_excluded, r.max_excluded);
    assert_eq!(fields(&r[0]), (0, 15, Some(1), false, false));
    assert_eq!(fields(&r[1]), (0, 1, None, true, false));
    assert_eq!(fields(&r[2]), (0, 25, Some(2), false, true));
    assert_eq!(fields(&r[3]), (-1, 1, None, true, true));
    // An integer's range is whole: no decimals, both bounds included.
    assert_eq!(fields(&r[4]), (1, 5, None, false, false));
    assert_eq!(r[0].text(None), "from 0 to 1.5");
    assert_eq!(r[2].text(None), "at least 0 and less than 0.25");
    assert_eq!(r[3].text(None), "greater than negative 1 and less than 1");
}

#[test]
fn both_bounds_included_is_written_from_to() {
    let text = RATIOS.replace("greater than 0 and at most 1", "at least 0 and at most 1");
    let e = tuml::parse(&text).unwrap_err();
    assert!(
        e.to_string()
            .contains("write \"from N to M\" when both bounds are in the range"),
        "{e}"
    );
}

#[test]
fn an_integer_bound_is_a_whole_number() {
    let text = RATIOS.replace("integer from 1 to 5", "integer from 1.5 to 5");
    let e = tuml::parse(&text).unwrap_err();
    assert!(e.to_string().contains("a whole number"), "{e}");
}

const ONE_SIDED: &str = "Model Checks, version 1.

A Check has:
  - utilisation: decimal at least 0
  - stiffness: decimal greater than 0.5
  - margin: decimal at most 1.25
  - slip: decimal less than negative 2
";

#[test]
fn a_range_with_one_bound_round_trips() {
    let m = tuml::parse(ONE_SIDED).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), ONE_SIDED);
}

#[test]
fn one_bound_stands_for_both_and_the_other_side_is_unbounded() {
    use tuml::ir::RangeSide::{Above, Below};
    let r = ranges(ONE_SIDED);
    let fields = |r: &Range| {
        (
            r.min,
            r.max,
            r.decimals,
            r.min_excluded,
            r.max_excluded,
            r.unbounded.clone(),
        )
    };
    assert_eq!(fields(&r[0]), (0, 0, None, false, false, Some(Above)));
    assert_eq!(fields(&r[1]), (5, 5, Some(1), true, false, Some(Above)));
    assert_eq!(
        fields(&r[2]),
        (125, 125, Some(2), false, false, Some(Below))
    );
    assert_eq!(fields(&r[3]), (-2, -2, None, false, true, Some(Below)));
    assert_eq!(r[0].text(None), "at least 0");
    assert_eq!(r[1].text(None), "greater than 0.5");
    assert_eq!(r[2].text(None), "at most 1.25");
    assert_eq!(r[3].text(None), "less than negative 2");
    // The missing side holds every value.
    assert!(r[0].has_min() && !r[0].has_max() && !r[0].is_whole());
    assert!(r[0].holds_whole(i64::MAX) && !r[0].holds_whole(-1));
    assert!(r[3].holds_whole(i64::MIN) && !r[3].holds_whole(-2));
}

#[test]
fn integers_and_measures_read_one_bound_for_the_gate_to_refuse() {
    // The parser reads it; the gate refuses it (R.RangeBound), with both
    // bounds as the fix.
    let text = "Model Counts, version 1.

A Pump has:
  - count: integer at least 0
  - force: measure in newtons at most 100
";
    let r = ranges(text);
    assert!(r.iter().all(|r| r.unbounded.is_some() && !r.is_whole()));
}

#[test]
fn a_second_bound_follows_and() {
    let text = ONE_SIDED.replace("at least 0\n", "at least 0 and\n");
    assert!(tuml::parse(&text).is_err());
}
