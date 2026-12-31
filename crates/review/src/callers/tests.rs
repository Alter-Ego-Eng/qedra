use super::*;
use crate::compare;
use qed_model::{lowering, tuml};

const TILL: &str = "Model Till, version 1.

A Currency is one of:
  - EUR
  - USD

A Buyer has:
  - email: text of at most 80 characters
  - points: integer from 0 to 100, initially 0
  - note: optional text of at most 40 characters

A Sale has:
  - total: integer from 0 to 5000
  - currency: Currency

State machine Steps for a Sale:
  - states: Draft (initial), Placed, Paid
  - on place, Draft becomes Placed
  - on pay with amount (integer from 0 to 5000), Placed becomes Paid
";

fn of(old: &str, new: &str) -> Vec<CalledRoute> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../profiles/local.toml");
    let profile = std::fs::read_to_string(root).unwrap();
    let profile = qed_mda::Profile::parse(&profile).unwrap();
    let read = |t: &str| lowering::lower(&tuml::parse(t).unwrap());
    let (o, n) = (read(old), read(new));
    let c = compare(&o, &n).unwrap();
    let on = |m: &Model| qed_mda::lower(m, &profile).unwrap();
    let (was, followed, will) = (on(&o), on(&c.followed), on(&n));
    routes(
        &c,
        Platforms {
            was: &was,
            followed: &followed,
            will: &will,
        },
    )
}

fn changed(from: &str, to: &str) -> Vec<CalledRoute> {
    assert!(TILL.contains(from), "{from}");
    of(TILL, &TILL.replace(from, to))
}

fn route<'r>(all: &'r [CalledRoute], method: &str, path: &str) -> &'r CalledRoute {
    let mut found = all.iter().filter(|r| r.method == method && r.path == path);
    found
        .next()
        .unwrap_or_else(|| panic!("{method} {path}: {all:#?}"))
}

fn said(all: &[Meeting]) -> Vec<(Difficulty, &str)> {
    all.iter()
        .map(|m| (m.difficulty.clone(), m.about.as_str()))
        .collect()
}

#[test]
fn nothing_changes_and_every_route_is_served() {
    let all = of(TILL, TILL);
    assert!(
        all.iter().all(|r| r.standing == Standing::Served),
        "{all:#?}"
    );
    route(&all, "POST", "/api/sales/{id}/pay");
}

#[test]
fn a_field_that_is_gone_is_refused_when_sent_and_missing_when_read() {
    let all = changed("  - note: optional text of at most 40 characters\n", "");
    let gone = [(Difficulty::FieldGone, "note")];
    let r = route(&all, "POST", "/api/buyers");
    assert_eq!(
        (said(&r.sending), said(&r.reading)),
        (gone.to_vec(), gone.to_vec())
    );
    let r = route(&all, "GET", "/api/buyers/{id}");
    assert_eq!(
        (said(&r.sending), said(&r.reading)),
        (vec![], gone.to_vec())
    );
    assert_eq!(route(&all, "GET", "/api/sales").standing, Standing::Served);
}

#[test]
fn a_field_with_a_new_name_is_gone_for_an_old_client() {
    let all = changed("points:", "credits:");
    let r = route(&all, "POST", "/api/buyers");
    // It has an initial value: nobody has to send the new one.
    assert_eq!(said(&r.sending), [(Difficulty::FieldGone, "points")]);
    let all = changed("total:", "sum:");
    let r = route(&all, "POST", "/api/sales");
    assert_eq!(
        said(&r.sending),
        [
            (Difficulty::FieldGone, "total"),
            (Difficulty::FieldNeeded, "sum")
        ]
    );
}

#[test]
fn a_new_field_must_be_sent_only_to_create_and_only_without_an_initial_value() {
    let line = "  - total: integer from 0 to 5000\n";
    let all = changed(line, &format!("{line}  - weight: integer from 0 to 9\n"));
    let needed = [(Difficulty::FieldNeeded, "weight")];
    assert_eq!(said(&route(&all, "POST", "/api/sales").sending), needed);
    assert_eq!(
        route(&all, "PATCH", "/api/sales/{id}").standing,
        Standing::Served
    );
    for optional in [
        "integer from 0 to 9, initially 0",
        "optional integer from 0 to 9",
    ] {
        let all = changed(line, &format!("{line}  - weight: {optional}\n"));
        assert!(
            all.iter().all(|r| r.standing == Standing::Served),
            "{all:#?}"
        );
    }
}

#[test]
fn limits_matter_to_who_sends_and_new_values_to_who_reads() {
    let all = changed(
        "points: integer from 0 to 100",
        "points: integer from 0 to 50",
    );
    let r = route(&all, "PATCH", "/api/buyers/{id}");
    assert_eq!(said(&r.sending), [(Difficulty::LimitsNarrower, "points")]);
    assert_eq!(r.sending[0].new.as_deref(), Some("from 0 to 50"));
    assert!(r.reading.is_empty());
    let wider = changed(
        "points: integer from 0 to 100",
        "points: integer from 0 to 200",
    );
    assert!(wider.iter().all(|r| r.standing == Standing::Served));

    let all = changed("  - USD\n", "  - USD\n  - GBP\n");
    let r = route(&all, "POST", "/api/sales");
    assert!(r.sending.is_empty());
    assert_eq!(
        said(&r.reading),
        [(Difficulty::ValueUnheard, "currency: GBP")]
    );
    let all = changed("  - USD\n", "");
    let r = route(&all, "POST", "/api/sales");
    assert_eq!(
        said(&r.sending),
        [(Difficulty::ValueRefused, "currency: USD")]
    );
    assert!(r.reading.is_empty());
}

#[test]
fn a_field_that_may_be_null_or_must_not_be() {
    let (must, may) = (
        "email: text of at most 80 characters",
        "email: optional text of at most 80 characters",
    );
    let all = changed(must, may);
    let r = route(&all, "GET", "/api/buyers");
    assert_eq!(said(&r.reading), [(Difficulty::MayBeNull, "email")]);
    assert!(route(&all, "POST", "/api/buyers").sending.is_empty());
    let back = of(&TILL.replace(must, may), TILL);
    for (method, path) in [("POST", "/api/buyers"), ("PATCH", "/api/buyers/{id}")] {
        let r = route(&back, method, path);
        assert_eq!(
            said(&r.sending),
            [(Difficulty::FieldNeeded, "email")],
            "{method}"
        );
    }
}

#[test]
fn an_event_has_an_address_parameters_and_a_condition() {
    // Under another name.
    let r = changed("on pay with", "on settle with");
    let r = route(&r, "POST", "/api/sales/{id}/pay").clone();
    assert!(
        matches!(r.standing, Standing::Readdressed | Standing::Withheld),
        "{r:?}"
    );
    // Gone.
    let all = changed("  - on place, Draft becomes Placed\n", "");
    assert_eq!(
        route(&all, "POST", "/api/sales/{id}/place").standing,
        Standing::Withheld
    );
    // With other parameters.
    let all = changed(
        "amount (integer from 0 to 5000)",
        "amount (integer from 0 to 900)",
    );
    let r = route(&all, "POST", "/api/sales/{id}/pay");
    assert_eq!(said(&r.sending), [(Difficulty::LimitsNarrower, "amount")]);
    // On another condition.
    let all = changed(
        "Placed becomes Paid",
        "Placed becomes Paid if the total is greater than 10",
    );
    let r = route(&all, "POST", "/api/sales/{id}/pay");
    assert_eq!(said(&r.sending), [(Difficulty::ConditionOther, "pay")]);
}

#[test]
fn a_class_with_a_new_name_is_at_another_address() {
    let new = TILL.replace("A Buyer", "A Patron");
    let all = of(TILL, &new);
    let r = route(&all, "GET", "/api/buyers/{id}");
    assert_eq!(
        (&r.standing, r.now.as_deref()),
        (&Standing::Readdressed, Some("/api/patrons/{id}"))
    );
    assert!(
        all.iter().all(|r| r.standing != Standing::Offered),
        "{all:#?}"
    );
}

#[test]
fn a_new_class_offers_routes_and_a_new_rule_may_refuse() {
    let new = format!(
        "{TILL}\nA Parcel has:\n  - weight: integer from 0 to 9\n\nRule \"small\" for a Sale:\n  the total is at most 900.\n"
    );
    let all = of(TILL, &new);
    assert_eq!(
        route(&all, "GET", "/api/parcels").standing,
        Standing::Offered
    );
    let r = route(&all, "PATCH", "/api/sales/{id}");
    assert_eq!(said(&r.sending), [(Difficulty::RuleOther, "small")]);
    assert_eq!(route(&all, "GET", "/api/sales").standing, Standing::Served);
}

/// One of everything else that a request or an answer may hold.
const STORE: &str = "Model Store, version 1.

A Colour is one of:
  - Red
  - Blue

A Size has:
  - width: integer from 1 to 99

A Thing has:
  - label: text of at least 2 and at most 40 characters
  - mail: text of at most 80 characters
  - weight: measure in grams from 0 to 500
  - height: measure in metres with 2 decimals from 0 to 9
  - scores: list of at least 1 and at most 8 integer from 0 to 50
  - size: Size
  - code: text of at least 4 and at most 40 characters, secret
  - colour: Colour

State machine Steps for a Thing:
  - states: Idle (initial), Sold
  - on sell with tint (Colour) and mass (measure in grams from 0 to 500), Idle becomes Sold

Query heavy things with least (integer from 0 to 500):
  each Thing such that the weight is at least the least.

Query colours in use:
  the distinct colour of each Thing.
";

fn stored(from: &str, to: &str) -> Vec<CalledRoute> {
    assert!(STORE.contains(from), "{from}");
    of(STORE, &STORE.replace(from, to))
}

/// What is narrower for who creates a thing: the field, what was, what is.
fn narrower_for(from: &str, to: &str) -> (String, String, String) {
    let all = stored(from, to);
    let r = route(&all, "POST", "/api/things");
    let [m] = r.sending.as_slice() else {
        panic!("{from} -> {to}: {r:#?}");
    };
    assert_eq!(
        m.difficulty,
        Difficulty::LimitsNarrower,
        "{from} -> {to}: {m:?}"
    );
    assert!(r.reading.is_empty(), "{r:#?}");
    let text = |t: &Option<String>| t.clone().unwrap();
    (m.about.clone(), text(&m.old), text(&m.new))
}

#[test]
fn every_limit_is_told_with_what_it_was() {
    for (from, to, about, was, is) in [
        (
            "at least 2 and at most 40",
            "at least 2 and at most 30",
            "label",
            "at most 40 characters",
            "at most 30 characters",
        ),
        (
            "at least 2 and at most 40",
            "at least 3 and at most 40",
            "label",
            "at least 2 characters",
            "at least 3 characters",
        ),
        (
            "at most 8 integer",
            "at most 5 integer",
            "scores",
            "at most 8 values",
            "at most 5 values",
        ),
        (
            "list of at least 1 and",
            "list of at least 2 and",
            "scores",
            "at least 1 values",
            "at least 2 values",
        ),
        (
            "at least 4 and at most 40",
            "at least 8 and at most 40",
            "code",
            "at least 4 characters",
            "at least 8 characters",
        ),
        (
            "mail: text of at most 80 characters",
            "mail: email address of at most 80 characters",
            "mail",
            "any",
            "email address",
        ),
    ] {
        let found = narrower_for(from, to);
        let (a, b, c) = (found.0.as_str(), found.1.as_str(), found.2.as_str());
        assert_eq!((a, b), (about, was), "{from} -> {to}");
        assert!(c.to_lowercase().contains(is) || c.contains("Email"), "{c}");
    }
}

#[test]
fn a_secret_is_sent_and_never_read() {
    let all = stored(
        "  - code: text of at least 4 and at most 40 characters, secret\n",
        "",
    );
    let r = route(&all, "POST", "/api/things");
    assert_eq!(said(&r.sending), [(Difficulty::FieldGone, "code")]);
    assert!(r.reading.is_empty(), "{r:#?}");
    let r = route(&all, "GET", "/api/things/{id}");
    assert_eq!(r.standing, Standing::Served, "{r:#?}");
    // Under the name a client sends, before and after.
    let all = stored("  - code: text", "  - pass phrase: text");
    let r = route(&all, "POST", "/api/things");
    assert_eq!(
        said(&r.sending),
        [
            (Difficulty::FieldGone, "code"),
            (Difficulty::FieldNeeded, "pass_phrase")
        ]
    );
}

#[test]
fn another_unit_or_another_object_inside_is_another_type() {
    for (from, to, about) in [
        // A count of hundredths, then of tenths: the same number, ten times as
        // much.
        ("with 2 decimals", "with 1 decimals", "height"),
        (
            "weight: measure in grams",
            "weight: measure in kilograms",
            "weight",
        ),
        (
            "width: integer from 1 to 99",
            "width: integer from 1 to 9",
            "size",
        ),
        (
            "scores: list of at least 1 and at most 8 integer from 0 to 50",
            "scores: integer from 0 to 50",
            "scores",
        ),
    ] {
        let all = stored(from, to);
        let r = route(&all, "POST", "/api/things");
        let other = [(Difficulty::TypeOther, about)];
        assert_eq!(said(&r.sending), other, "{from} -> {to}");
        assert_eq!(said(&r.reading), other, "{from} -> {to}");
    }
    // Its words are not what a client sends.
    let all = stored(
        "  - width: integer from 1 to 99\n",
        "  - width: integer from 1 to 99\n    > From side to side.\n",
    );
    assert!(all.iter().all(|r| r.standing == Standing::Served));
}

#[test]
fn an_event_takes_values_and_measures() {
    let all = stored("  - Blue\n", "");
    let sell = route(&all, "POST", "/api/things/{id}/sell");
    assert_eq!(
        said(&sell.sending),
        [(Difficulty::ValueRefused, "tint: Blue")]
    );
    let all = stored("mass (measure in grams", "mass (measure in kilograms");
    let sell = route(&all, "POST", "/api/things/{id}/sell");
    assert_eq!(said(&sell.sending), [(Difficulty::TypeOther, "mass")]);
    let all = stored(" and mass (measure in grams from 0 to 500)", "");
    let sell = route(&all, "POST", "/api/things/{id}/sell");
    assert_eq!(said(&sell.sending), [(Difficulty::FieldGone, "mass")]);
}

fn query<'r>(all: &'r [CalledRoute], part: &str) -> &'r CalledRoute {
    let mut found = all.iter().filter(|r| r.path.contains(part));
    found.next().unwrap_or_else(|| panic!("{part}: {all:#?}"))
}

#[test]
fn a_query_has_parameters_a_condition_and_an_answer() {
    let all = stored(
        "least (integer from 0 to 500)",
        "least (integer from 0 to 90)",
    );
    let r = query(&all, "heavy");
    assert_eq!(said(&r.sending), [(Difficulty::LimitsNarrower, "least")]);
    // The same question finds other things.
    let all = stored("is at least the least", "is greater than the least");
    let r = query(&all, "heavy");
    assert!(r.sending.is_empty());
    assert_eq!(
        said(&r.reading),
        [(Difficulty::ConditionOther, "heavy things")]
    );
    // What it answers with is a whole thing, or one value of each.
    let all = stored("  - mail: text of at most 80 characters\n", "");
    let gone = [(Difficulty::FieldGone, "mail")];
    assert_eq!(said(&query(&all, "heavy").reading), gone);
    assert_eq!(query(&all, "colours").standing, Standing::Served);
}
