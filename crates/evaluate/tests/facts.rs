//! What a program is told: findings, reasons and misfits.

use qed_evaluate::{Options, Program, World};
use qed_model::library::{Cause, Judgement, Outcome, Relation};
use qed_model::tuml;

fn judge(model: &str, facts: &str, closed: bool, options: Options) -> Vec<Judgement> {
    let program = Program::new(tuml::parse(model).unwrap());
    let world = World::of_facts(&program, facts, closed).unwrap();
    assert!(world.misfits().is_empty(), "{:?}", world.misfits());
    world.judge(options)
}

fn one(rule: &str, facts: &str) -> Judgement {
    let model = format!("{BOX}\nRule \"asked\" for a Box:\n  {rule}.\n");
    let mut all = judge(&model, facts, false, Options::default());
    all.retain(|j| j.name == "asked");
    all.remove(0)
}

const BOX: &str = "Model Boxes, version 1.

A Kind is one of: Open, Closed.

A Box has:
  - width: measure in metres with 2 decimals from 0.1 to 9
  - depth: measure in metres with 2 decimals from 0.1 to 9
  - floor: measure in square metres from 0 to 100
  - kind: Kind
  - count: integer from 0 to 100
  - sizes: list of at most 6 integer from 0 to 50
  - owner: text of at most 20 characters, personal data
  - pin: text of at most 20 characters, secret
";

fn boxed(values: &str) -> String {
    format!(r#"[{{"class": "Box", "name": "b", "values": {{{values}}}}}]"#)
}

#[test]
fn a_finding_says_what_was_measured_in_the_units_of_the_model() {
    let j = one("the width is at least 1.2", &boxed(r#""width": 0.95"#));
    assert_eq!(j.outcome, Outcome::Fails);
    let f = &j.findings[0];
    assert_eq!(f.condition, "the width is at least 1.2");
    assert_eq!(
        [&f.measured, &f.bound, &f.unit, &f.difference, &f.feature].map(|x| x.as_deref().unwrap()),
        ["0.95", "1.2", "metres", "0.25", "Box.width"]
    );
    assert_eq!(f.relation, Some(Relation::AtLeast));
    // Converted, and written with the number first.
    let j = one(
        "1500 is less than the width in millimetres",
        &boxed(r#""width": "1.25""#),
    );
    let f = &j.findings[0];
    assert_eq!(f.measured.as_deref(), Some("1250"));
    assert_eq!(f.unit.as_deref(), Some("millimetres"));
    assert_eq!(f.relation, Some(Relation::More));
}

#[test]
fn only_the_comparisons_at_fault_are_said() {
    let facts = boxed(r#""count": 3, "width": 1, "depth": 2, "kind": "open""#);
    let j = one("the count is at least 5 and the width is at most 4", &facts);
    assert_eq!(j.findings.len(), 1);
    assert!(j.findings[0].ways.is_empty());
    let j = one(
        "the count is at least 5 or the kind is equal to Closed",
        &facts,
    );
    assert_eq!(j.findings.len(), 2);
    assert_eq!(ways(&j), [[(1, 1)], [(1, 2)]]);
    assert_eq!(j.findings[1].measured.as_deref(), Some("Open"));
    // Under `not`, what was asked for is the opposite.
    let j = one("not (the count is at most 5)", &facts);
    assert_eq!(j.findings[0].relation, Some(Relation::More));
}

fn ways(j: &Judgement) -> Vec<Vec<(i64, i64)>> {
    let of = |f: &qed_model::library::Finding| f.ways.iter().map(|w| (w.choice, w.way)).collect();
    j.findings.iter().map(of).collect()
}

/// What to put right can be read from the findings: one way of each choice,
/// and all of that way.
#[test]
fn choices_within_a_rule_are_told_apart() {
    let facts = boxed(r#""width": 5, "depth": 6, "count": 3, "sizes": [30, 41]"#);
    let j = one(
        "(the width is at most 1 and the depth is at most 2) or (the depth is at most 1 and the width is at most 2)",
        &facts,
    );
    assert_eq!(ways(&j), [[(1, 1)], [(1, 1)], [(1, 2)], [(1, 2)]]);
    let j = one(
        "for each size of the sizes, (the size is at most 20 or the count is at least 9)",
        &facts,
    );
    assert_eq!(ways(&j), [[(1, 1)], [(1, 2)], [(2, 1)], [(2, 2)]]);
}

#[test]
fn elements_are_said_by_their_place() {
    let j = one(
        "for each size of the sizes, the size is at most 20",
        &boxed(r#""sizes": [5, 30, 20, 41]"#),
    );
    let paths: Vec<_> = j.findings.iter().map(|f| f.path.join("/")).collect();
    assert_eq!(paths, ["2", "4"]);
}

#[test]
fn numbers_known_between_bounds_decide() {
    let unknown = r#"{"unknown": "lost"}"#;
    for (rule, values, outcome) in [
        // The smallest known already fails; the largest already holds.
        (
            "the smallest of the sizes is at least 10",
            format!("[5, {unknown}]"),
            Outcome::Fails,
        ),
        (
            "the largest of the sizes is at least 10",
            format!("[12, {unknown}]"),
            Outcome::Holds,
        ),
        (
            "the smallest of the sizes is at least 10",
            format!("[12, {unknown}]"),
            Outcome::Undecided,
        ),
        (
            "the sum of the sizes is at most 40",
            format!("[30, 20, {unknown}]"),
            Outcome::Fails,
        ),
        (
            "the sum of the sizes is at most 100",
            format!("[30, 20, {unknown}]"),
            Outcome::Holds,
        ),
        (
            "the number of the sizes is equal to 2",
            format!("[30, {unknown}]"),
            Outcome::Holds,
        ),
        (
            "the number of the sizes is at least 2",
            r#"{"unknown": "x", "known": [1, 2]}"#.into(),
            Outcome::Holds,
        ),
        (
            "the number of the sizes is at most 2",
            r#"{"unknown": "x", "known": [1, 2]}"#.into(),
            Outcome::Undecided,
        ),
        (
            "the count is equal to 3 or the sum of the sizes is less than 10",
            "[1]".into(),
            Outcome::Holds,
        ),
    ] {
        let j = one(rule, &boxed(&format!(r#""sizes": {values}"#)));
        assert_eq!(j.outcome, outcome, "{rule} on {values}: {j:?}");
    }
}

/// A number known within limits (step 48): the rule holds when it does on both
/// sides, fails when it fails on both, and is undecided between.
#[test]
fn a_number_known_within_limits_decides_when_both_ends_do() {
    for (given, bound, outcome) in [
        (r#"{"value": 1.2, "within": 0.01}"#, "1.19", Outcome::Holds),
        (
            r#"{"value": "1.20", "within": "0.01"}"#,
            "1.195",
            Outcome::Undecided,
        ),
        (r#"{"value": 1.2, "within": 0.01}"#, "1.211", Outcome::Fails),
        (r#"{"value": 1.2, "within": 0}"#, "1.2", Outcome::Holds),
        // 0.5 percent of 2 is 0.01.
        (r#"{"value": 2, "percent": 0.5}"#, "1.99", Outcome::Holds),
        (
            r#"{"value": 2, "percent": 0.5}"#,
            "1.991",
            Outcome::Undecided,
        ),
        // The width is at least 0.1, whatever the limits are.
        (r#"{"value": 0.2, "within": 5}"#, "0.1", Outcome::Holds),
    ] {
        let rule = format!("the width is at least {bound}");
        let j = one(&rule, &boxed(&format!(r#""width": {given}"#)));
        assert_eq!(j.outcome, outcome, "{rule} on {given}: {j:?}");
    }
    // It goes through what is computed: 1.19 × 2 to 1.21 × 2.
    let values = r#""width": {"value": 1.2, "within": 0.01, "source": "a tape"}, "depth": 2"#;
    let area = |bound: &str| {
        let rule = format!("the width times the depth is at least {bound} square metres");
        one(&rule, &boxed(values))
    };
    assert_eq!(area("2.38").outcome, Outcome::Holds);
    assert_eq!(area("2.43").outcome, Outcome::Fails);
    let j = area("2.4");
    assert_eq!(j.outcome, Outcome::Undecided);
    let [r] = j.reasons.as_slice() else {
        panic!("{j:?}")
    };
    assert_eq!(
        (&r.cause, r.feature.as_deref(), r.text.as_str()),
        (
            &Cause::Uncertain,
            Some("width"),
            "give or take 0.01, a tape"
        )
    );
    let j = one(
        "the width is at least 1.991",
        &boxed(r#""width": {"value": 2, "percent": 0.5}"#),
    );
    assert_eq!(j.reasons[0].text, "give or take 0.5 percent");
}

#[test]
fn limits_that_say_nothing_are_told() {
    let program = Program::new(tuml::parse(BOX).unwrap());
    for (values, rule, said) in [
        (
            r#""width": {"value": 1.2, "within": -1}"#,
            "I.Type",
            "no number of zero or more",
        ),
        (
            r#""width": {"value": 1.2, "within": 1, "percent": 1}"#,
            "I.Type",
            "one of within and percent",
        ),
        (r#""width": {"within": 1}"#, "I.Type", "of no value"),
        (
            r#""width": {"value": 1, "value": 2, "within": 1}"#,
            "I.Type",
            "twice",
        ),
        (
            r#""width": {"value": 99, "within": 1}"#,
            "I.Range",
            "the width is a number",
        ),
        (
            r#""pin": {"value": "1", "within": 1}"#,
            "I.Type",
            "only a number is known within limits",
        ),
    ] {
        let world = World::of_facts(&program, &boxed(values), false).unwrap();
        let [m] = world.misfits() else {
            panic!("{values}: {:?}", world.misfits())
        };
        assert!(
            m.rule == rule && m.message.contains(said),
            "{values}: {m:?}"
        );
    }
}

#[test]
fn an_undecided_rule_says_what_it_depends_on_and_no_more() {
    let facts =
        boxed(r#""count": {"unknown": "no counter"}, "width": 1, "kind": {"unknown": "x"}"#);
    let j = one(
        "the count is at least 5 and (the width is at most 4 or the kind is equal to Closed)",
        &facts,
    );
    assert_eq!(j.outcome, Outcome::Undecided);
    let r: Vec<_> = j
        .reasons
        .iter()
        .map(|r| (r.feature.as_deref(), r.text.as_str()))
        .collect();
    assert_eq!(r, [(Some("count"), "no counter")]);
    // What the facts do not speak of is unknown too.
    let j = one("the depth is at most 4", &facts);
    assert_eq!(j.reasons[0].cause, Cause::NotGiven);
}

#[test]
fn a_division_by_zero_and_a_root_are_no_exception() {
    let zero = boxed(r#""count": 0, "floor": 2"#);
    let j = one("10 / the count is at most 5", &zero);
    assert_eq!(
        (j.outcome, &j.reasons[0].cause),
        (Outcome::Undecided, &Cause::NoValue)
    );
    let j = one(
        "the count is equal to 0 or 10 / the count is at most 5",
        &zero,
    );
    assert_eq!(j.outcome, Outcome::Holds);
    let j = one("√(the count) is at most 1.5", &boxed(r#""count": 2"#));
    assert_eq!(j.outcome, Outcome::Holds);
}

#[test]
fn personal_data_is_shown_when_asked_and_secrets_never() {
    let model = format!(
        "{BOX}\nRule \"long\" for a Box:\n  the length of the owner is at least 9 and the length of the pin is at least 9.\n"
    );
    let facts = boxed(r#""owner": "Ada", "pin": "1234""#);
    for (personal, shown) in [(false, [None, None]), (true, [Some("3"), None])] {
        let options = Options {
            personal,
            ..Options::default()
        };
        let j = judge(&model, &facts, false, options).remove(0);
        let measured: Vec<_> = j.findings.iter().map(|f| f.measured.as_deref()).collect();
        assert_eq!(measured, shown);
        let hidden: Vec<_> = j.findings.iter().map(|f| f.hidden).collect();
        assert_eq!(hidden, [!personal, true]);
    }
}

#[test]
fn a_rule_ends_within_its_steps() {
    let model = format!(
        "{BOX}\nRule \"long\" for a Box:\n  (starting at the count, the x becomes the x plus 1 until the x is equal to 0, at most 10000 times) is at least 0.\n"
    );
    let options = Options {
        steps: 1000,
        ..Options::default()
    };
    let j = judge(&model, &boxed(r#""count": 1"#), false, options).remove(0);
    assert_eq!(j.outcome, Outcome::Undecided);
    assert_eq!(j.reasons[0].cause, Cause::TooMuchWork);
}

const OWNED: &str = "Model Owned, version 1.

A Floor has:
  - level: integer from 0 to 9

A Room has:
  - area: integer from 0 to 90

Rule \"rooms\" for a Floor:
  the number of the rooms is at least 2.

Rule \"low\" for a Room:
  the level of the floor is at most 3.

Association Holds:
  - floor: Floor
  - rooms: list of Room
";

#[test]
fn links_are_read_at_either_end_and_open_unless_closed() {
    let facts = r#"[{"class": "Floor", "name": "f", "values": {"level": 5}},
        {"class": "Room", "name": "r", "values": {"floor": "f"}}]"#;
    let outcomes = |closed| -> Vec<Outcome> {
        let all = judge(OWNED, facts, closed, Options::default());
        all.into_iter().map(|j| j.outcome).collect()
    };
    assert_eq!(outcomes(false), [Outcome::Undecided, Outcome::Fails]);
    assert_eq!(outcomes(true), [Outcome::Fails, Outcome::Fails]);
}

#[test]
fn what_does_not_fit_is_said_and_unknown() {
    let program = Program::new(tuml::parse(OWNED).unwrap());
    let facts = r#"[{"class": "Floor", "name": "f", "values": {"level": 50, "colour": 1}},
        {"class": "Room", "name": "r", "values": {"area": 2.5, "floor": "g"}},
        {"class": "Room", "name": "r", "values": {"floor": "r"}},
        {"class": "Attic", "name": "a"}]"#;
    let world = World::of_facts(&program, facts, true).unwrap();
    let rules: Vec<_> = world
        .misfits()
        .iter()
        .map(|m| (m.object.as_str(), m.feature.as_deref(), m.rule.as_str()))
        .collect();
    assert_eq!(
        rules,
        [
            ("a", None, "I.Class"),
            ("r", None, "I.Name"),
            ("f", Some("level"), "I.Range"),
            ("f", Some("colour"), "I.Slot"),
            ("r", Some("area"), "I.Type"),
            ("r", Some("floor"), "I.Object"),
            ("r", Some("floor"), "I.Type"),
        ]
    );
    let low = world.judge(Options::default()).remove(1);
    assert_eq!(low.outcome, Outcome::Undecided);
    assert_eq!(low.reasons[0].cause, Cause::Unfit);
}
