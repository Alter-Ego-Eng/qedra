//! Questions put to a person, and what they answer (step 55).

use qed_evaluate::answering::{self, Answer};
use qed_evaluate::{Options, Program, Waited, World};
use qed_model::library::{Cause, Outcome};
use qed_model::tuml;

const FREIGHT: &str = "Model Freight, version 1.

A Material is one of: Wood, Steel, Cardboard.

A Crate has:
  - width: measure in metres with 2 decimals from 0.1 to 9
  - strength: measure in kilograms with 2 decimals from 1 to 500
    > The most its floor carries.
  - material: Material
  - sealed: boolean
  - label: optional text of at most 10 characters
  - pin: text of at most 20 characters, secret

A Parcel has:
  - weight: measure in kilograms with 2 decimals from 0.01 to 2000
  - pieces: integer from 1 to 100
  - balance: decimal
  - sent: date
  - receiver: text of at most 20 characters, personal data

Association Packs:
  - crate: Crate
  - parcels: list of Parcel

Rule \"not too heavy\" for a Crate:
  (the sum, for each parcel of the parcels, of the weight of the parcel) is at most the strength.

Rule \"strong or sealed\" for a Crate:
  the strength is at least 100 or the sealed is equal to true.

Rule \"kept\" for a Crate:
  the pin is not equal to \"0000\".

Preference \"easy to recycle\" for a Crate:
  the material is not equal to Steel.
  - weight 2
  - source \"The carrier's guide\"
";

const FACTS: &str = r#"[
    {"class": "Crate", "name": "c1", "values": {"parcels": ["p1", "p2"]}},
    {"class": "Parcel", "name": "p1", "values": {"weight": 20}},
    {"class": "Parcel", "name": "p2", "values": {"weight": {"unknown": "no label"}}}]"#;

fn waited(facts: &str) -> Waited {
    let program = Program::new(tuml::parse(FREIGHT).unwrap());
    let world = World::of_facts(&program, facts, true).unwrap();
    assert!(world.misfits().is_empty(), "{:?}", world.misfits());
    world.inquire(Options::default())
}

#[test]
fn what_the_most_rules_wait_for_is_asked_first() {
    let w = waited(FACTS);
    let asked: Vec<_> = (w.inquiries.iter())
        .map(|i| (i.question.as_str(), i.decides.len()))
        .collect();
    assert_eq!(
        asked,
        [
            (
                "What is the strength of Crate c1, in kilograms, from 1 to 500?",
                2
            ),
            ("What is the sealed of Crate c1: yes or no?", 1),
            (
                "What is the material of Crate c1: Wood, Steel or Cardboard?",
                1
            ),
            // Somebody already said that nobody knows it.
            (
                "What is the weight of Parcel p2, in kilograms, from 0.01 to 2000?",
                1
            ),
        ]
    );
    let strength = &w.inquiries[0];
    assert_eq!(
        strength.description.as_deref(),
        Some("The most its floor carries.")
    );
    assert_eq!(strength.cause, Cause::NotGiven);
    assert_eq!(strength.decides[1].name, "strong or sealed");
    assert_eq!(w.inquiries[2].choices, ["Wood", "Steel", "Cardboard"]);
    assert_eq!(w.inquiries[3].reason, "no label");
    // A secret is never asked for, and never passed over.
    let others: Vec<_> = w.others.iter().map(|r| r.feature.as_deref()).collect();
    assert_eq!(others, [Some("pin")]);
}

/// A value known within limits is asked again when a closer one would decide.
#[test]
fn a_closer_value_is_asked_for() {
    let w = waited(
        r#"[{"class": "Crate", "name": "c", "values": {"parcels": [], "sealed": false,
            "strength": {"value": 100, "within": 1}, "material": "Wood", "pin": "1"}}]"#,
    );
    let [i] = w.inquiries.as_slice() else {
        panic!("{w:?}")
    };
    assert_eq!(
        i.question,
        "What is the strength of Crate c, in kilograms, from 1 to 500, closer than give or take 1?"
    );
    assert!(w.others.is_empty(), "{w:?}");
}

fn read(value: &str, text: &str) -> Result<Answer, String> {
    let program = Program::new(tuml::parse(FREIGHT).unwrap());
    let (class, feature) = value.split_once('.').unwrap();
    answering::read(&program, class, feature, text)
}

#[test]
fn what_people_write_is_read_and_said_again() {
    for (value, text, fact, said) in [
        ("Parcel.weight", "12.5", "12.5", "12.5 kilograms"),
        ("Parcel.weight", " 12500 grams ", "12.5", "12.5 kilograms"),
        ("Parcel.weight", "1 tonne", "1000", "1000 kilograms"),
        (
            "Parcel.weight",
            "12.5 give or take 0.2",
            r#"{"value":12.5,"within":0.2,"source":""}"#,
            "from 12.3 to 12.7 kilograms",
        ),
        (
            "Parcel.weight",
            "12.5 kilograms give or take 200 grams, a scale",
            r#"{"value":12.5,"within":0.2,"source":"a scale"}"#,
            "from 12.3 to 12.7 kilograms, a scale",
        ),
        (
            "Parcel.weight",
            "2000 grams +/- 100",
            r#"{"value":2,"within":0.1,"source":""}"#,
            "from 1.9 to 2.1 kilograms",
        ),
        (
            "Parcel.weight",
            "200 give or take 2 percent",
            r#"{"value":200,"within":4,"source":""}"#,
            "from 196 to 204 kilograms",
        ),
        // About: one of the last digit that is not a zero.
        (
            "Parcel.weight",
            "about 12",
            r#"{"value":12,"within":1,"source":"said as about"}"#,
            "from 11 to 13 kilograms",
        ),
        (
            "Parcel.weight",
            "About 12.5 kilograms, the driver",
            r#"{"value":12.5,"within":0.1,"source":"the driver"}"#,
            "from 12.4 to 12.6 kilograms, the driver",
        ),
        (
            "Parcel.weight",
            "about 1200",
            r#"{"value":1200,"within":100,"source":"said as about"}"#,
            "from 1100 to 1300 kilograms",
        ),
        // What the limits leave is never more than the range.
        (
            "Parcel.pieces",
            "about 100",
            r#"{"value":100,"within":100,"source":"said as about"}"#,
            "from 1 to 100",
        ),
        // Between two values of the attribute: the limits take the rest in.
        (
            "Crate.width",
            "about 1234 millimetres",
            r#"{"value":1.23,"within":0.005,"source":"said as about"}"#,
            "from 1.225 to 1.235 metres",
        ),
        ("Parcel.balance", "negative 3.5", "-3.5", "-3.5"),
        ("Parcel.balance", "-3.5", "-3.5", "-3.5"),
        ("Crate.sealed", "Yes", "true", "yes"),
        ("Crate.material", "cardboard", r#""Cardboard""#, "Cardboard"),
        ("Crate.label", "none", "null", "there is none"),
        ("Crate.label", "fragile", r#""fragile""#, r#""fragile""#),
        (
            "Crate.label",
            r#""unknown""#,
            r#""unknown""#,
            r#""unknown""#,
        ),
        (
            "Parcel.sent",
            "2026-12-24",
            r#""2026-12-24""#,
            r#""2026-12-24""#,
        ),
        (
            "Parcel.weight",
            "unknown, no label",
            r#"{"unknown":"no label"}"#,
            "not known: no label",
        ),
        (
            "Parcel.weight",
            "Unknown",
            r#"{"unknown":"not known to who was asked"}"#,
            "not known: not known to who was asked",
        ),
        (
            "Parcel.receiver",
            "Ada",
            r#""Ada""#,
            "read, and not repeated here: it is personal data",
        ),
    ] {
        let a = read(value, text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!((a.fact.as_str(), a.said.as_str()), (fact, said), "{text}");
    }
}

#[test]
fn what_cannot_be_read_says_what_may_be_written() {
    for (value, text, why) in [
        ("Parcel.weight", "", "there is no answer"),
        ("Parcel.weight", "heavy", "write a number, such as 12.5"),
        ("Parcel.weight", "12,5", "a point and no comma"),
        ("Parcel.weight", "1.2.3", "write a number"),
        (
            "Parcel.weight",
            "12 kg",
            "write the unit in full, as the question does, kilograms",
        ),
        (
            "Parcel.weight",
            "12 metres",
            "do not measure the same as kilograms",
        ),
        ("Parcel.weight", "5000", "from 0.01 to 2000"),
        ("Parcel.weight", "12.345", "at most 2 decimals"),
        ("Parcel.weight", "about 12 give or take 1", "not both"),
        ("Parcel.weight", "12 give or take", "write a number"),
        ("Parcel.weight", "12 give or take -1", "zero or more"),
        ("Parcel.weight", "none", "write a number"),
        ("Parcel.weight", "unknown why", "a comma and why"),
        ("Parcel.pieces", "3 kilograms", "the pieces has no unit"),
        ("Crate.sealed", "maybe", "write yes or no"),
        ("Crate.material", "glass", "write Wood, Steel or Cardboard"),
        (
            "Crate.label",
            "much too long a label",
            "at most 10 characters",
        ),
        ("Crate.pin", "1234", "no one answer gives it"),
        ("Crate.parcels", "p1", "no value called parcels"),
        ("Box.width", "1", "no class Box"),
    ] {
        let e = read(value, text).expect_err(text);
        assert!(e.contains(why), "{text}: {e}");
    }
}

/// An interview to its end: each question answered once, and nothing waits.
#[test]
fn answers_settle_what_was_waited_for() {
    let program = Program::new(tuml::parse(FREIGHT).unwrap());
    let mut facts: serde_json::Value = serde_json::from_str(FACTS).unwrap();
    facts[0]["values"]["pin"] = "1234".into();
    for _ in 0..10 {
        let text = facts.to_string();
        let world = World::of_facts(&program, &text, true).unwrap();
        let w = world.inquire(Options::default());
        let Some(q) = w.inquiries.first() else {
            assert!(w.others.is_empty(), "{w:?}");
            let all = world.judge(Options::default());
            assert!(
                all.iter().all(|j| j.outcome != Outcome::Undecided),
                "{all:?}"
            );
            return;
        };
        let answer = match q.feature.as_str() {
            "weight" => "about 12 kilograms",
            "strength" => "0.06 tonnes",
            "sealed" => "yes",
            _ => &q.choices[0],
        };
        let a = answering::read(&program, &q.class_name, &q.feature, answer).unwrap();
        let object = (facts.as_array_mut().unwrap().iter_mut())
            .find(|o| o["name"] == q.object.as_str())
            .unwrap();
        object["values"][&q.feature] = serde_json::from_str(&a.fact).unwrap();
    }
    panic!("the interview does not end: {facts}");
}
