//! The `rust-no-std` cartridge: deterministic output matching the committed
//! files, integer types from ranges, and refusals. The generated crate is
//! compiled, linted and tested in `scripts/check-embedded.sh`.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_rust_no_std::RustNoStd;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn generate_text(text: &str) -> Result<Emitter, CartridgeError> {
    let model = qed_model::tuml::parse(text).unwrap();
    let mut out = Emitter::default();
    RustNoStd.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "embedded",
            platform: None,
            cartridges: &["rust-no-std".to_string()],
            settings: None,
        },
        &mut out,
    )?;
    Ok(out)
}

#[test]
fn output_is_deterministic_and_committed() {
    let text = std::fs::read_to_string(root().join("model/domain/pump.tuml")).unwrap();
    let a = generate_text(&text).unwrap();
    assert_eq!(a.files(), generate_text(&text).unwrap().files());
    for profile in ["embedded", "wasm"] {
        for (name, body) in a.files() {
            let path = format!("generated/{profile}/pump/rust-no-std/{name}");
            let committed = std::fs::read_to_string(root().join(&path)).unwrap();
            assert_eq!(&committed, body, "{path} is stale: run `qed gen {profile}`");
        }
    }
}

#[test]
fn integer_types_come_from_the_ranges() {
    let out = generate_text(
        "Model Probe, version 1.\n\nA Probe has:\n  - small: integer from 0 to 255, initially 0\n  - medium: integer from 0 to 256, initially 0\n  - temperature: integer from negative 40 to 125, initially 20\n  - offset: integer from negative 40000 to 40000, initially 0\n  - ok: boolean, initially true\n",
    )
    .unwrap();
    let lib = &out.files()["src/lib.rs"];
    for field in [
        "    small: u8,",
        "    medium: u16,",
        "    temperature: i8,",
        "    offset: i32,",
        "    ok: bool,",
    ] {
        assert!(lib.contains(field), "missing `{field}` in:\n{lib}");
    }
    assert!(
        lib.contains("#![no_std]\n#![forbid(unsafe_code)]\n"),
        "{lib}"
    );
    // Bounds the type already guarantees are not checked.
    assert!(!lib.contains("small <= 255"), "{lib}");
    assert!(lib.contains("holds &= medium <= 256;"), "{lib}");
    assert!(
        lib.contains("holds &= (-40..=125).contains(&temperature);"),
        "{lib}"
    );
}

#[test]
fn unsafe_models_are_refused_with_the_element() {
    let head = "Model M, version 1.\n\nA Box has:\n";
    match generate_text(&format!("{head}  - count: integer, initially 0\n")) {
        Err(CartridgeError::Unsupported { element, reason }) => {
            assert_eq!(element, "Box.count");
            assert!(
                reason.contains("no_std Rust types have a fixed width"),
                "{reason}"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    match generate_text(&format!("{head}  - opened: moment\n")) {
        Err(CartridgeError::Unsupported { element, reason }) => {
            assert_eq!(element, "Box.opened");
            assert!(reason.contains("is a moment or a date"), "{reason}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// A sum with a loop or a sum inside: the function the sum moves into is
/// given the object for the lists it reads, and declares only names that
/// hide none of the model's (here the argument `value`).
#[test]
fn folds_inside_a_sum_read_the_object_and_hide_no_name() {
    let out = generate_text(
        "Model Tray, version 1.

A Tray has:
  - cells: list of at most 4 integer from 0 to 9

Rule \"some pair\" for a Tray:
  (the sum, for each cell of the cells, of (1 if there is an other of the cells such that the other is greater than the cell, otherwise 0)) is at most 4.

State machine Use for a Tray:
  - states: Open (initial)
  - on put with value (integer from 0 to 9), Open becomes Open if the number of the cells is less than 4 and (the sum, for each cell of the cells, of (the cell plus (the sum, for each other of the cells, of the other plus the value))) is at most 400, then add the value to the cells
",
    )
    .unwrap();
    let lib = &out.files()["src/lib.rs"];
    for wanted in [
        "fn sum_1(values: &List<u8, 4>, this: &Tray) -> i32 {",
        "this.cells.any_int(|other| other > cell)",
        "fn sum_3(values: &List<u8, 4>, this: &Tray, value: i32) -> i32 {",
        "for &value_1 in values.as_slice() {",
        "let cell = i32::from(value_1);",
        "total += cell + sum_2(&this.cells, value);",
    ] {
        assert!(lib.contains(wanted), "missing `{wanted}` in:\n{lib}");
    }
}

/// A model of edge cases (`edges.tuml`): names Rust or the crate reserves,
/// sums inside sums, choices long enough for a function, one function for
/// two classes, operations of the integrator and of the model.
#[test]
fn edge_cases_are_named_ordered_and_written_with_care() {
    let out = generate_text(include_str!("edges.tuml")).unwrap();
    let lib = &out.files()["src/lib.rs"];
    for wanted in [
        // Reserved words, and names the generated code declares.
        "    fn r#type(&self) -> bool;",
        "        self_value: i32,",
        "pub fn r#become(",
        // Each function is numbered after those it calls.
        "fn sum_2(values: &List<i32, 6>, this: &Match) -> i32 {",
        "total += value + sum_1(&this.amounts, value);",
        "fn choice_2(amounts: &List<u8, 300>, level: i32, that: i32, total: i32) -> i32 {",
        "fn rounds_1(this_1: &Match, worth: i32, start: i32) -> i32 {",
        "fn rounds_2(start: i32, start_1: i32) -> i32 {",
        // Values already of 32 bits are not converted to them.
        "let level = value;",
        // Two cases, the first a negation: the other comes first.
        "if (500..=240_000).contains(&first_amount) {\n        None\n    } else {\n        Some(first_amount)\n    }",
        "if colour == Next::Usd {\n        Next::InTransit\n    } else {\n        Next::Eur\n    }",
        // Two negations are none.
        "&& (-2..=2_999_999).contains(&total) &&",
        // A chain too long for its line is broken in its place.
        "let blend_result = library\n                .blend(self.levels.ints(), following, self.currency)\n                .ok_or(Refusal::Refused)?;",
        "let slot = self\n            .items\n            .get_mut(usize::from(self.len))\n            .ok_or(Refusal::RuleBroken)?;",
        "f.debug_struct(\"Other\").finish_non_exhaustive()",
    ] {
        assert!(lib.contains(wanted), "missing `{wanted}` in:\n{lib}");
    }
    // The same sum of two classes is one function.
    assert_eq!(lib.matches("sum_3(&self.levels)").count(), 2, "{lib}");
    assert_eq!(lib.matches("fn sum_3(").count(), 1, "{lib}");
    // No method of the list is left unused.
    for method in ["any_int", "items", "last", "smallest", "clear"] {
        assert!(lib.contains(&format!(".{method}(")), "{method} in:\n{lib}");
    }
}

/// What the crate cannot hold is refused by the transformation, with the
/// element.
#[test]
fn the_transformation_refuses_with_the_element() {
    let text = "Model Rooms, version 1.

A Room has:
  - width: measure in metres with 2 decimals from 0 to 5, initially 0.5
";
    match generate_text(text) {
        Err(CartridgeError::Transformation(e)) => {
            assert_eq!(e, "Room.width: the initial value does not match the type");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    let text = "Model Lamps, version 1.

A Hue is one of: Red, Green.

A Lamp has:
  - hues: list of at most 4 Hue

Rule \"few red\" for a Lamp:
  (the sum, for each hue of the hues, of (1 if the hue is equal to Red, otherwise 0)) is at most 2.
";
    match generate_text(text) {
        Err(CartridgeError::Transformation(e)) => {
            assert!(
                e.starts_with("Lamp.fewRed: a sum over a list of integers"),
                "{e}"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The function of a value reads the object and its lists through its own
/// arguments, also in the functions it calls; and a list has the methods
/// that only the condition of a query needs.
#[test]
fn functions_read_only_what_they_are_given() {
    let tray = "Model Tray, version 1.

A Tray has:
  - cells: list of at most 4 integer from 0 to 9
  - spares: list of at most 4 integer from 0 to 9
  - amount: integer from 0 to 100, initially 0

";
    let lib = |rest: &str| {
        let out = generate_text(&format!("{tray}{rest}")).unwrap();
        out.files()["src/lib.rs"].clone()
    };
    let nested = lib("Rule \"threefold\" for a Tray:
  (the sum, for each cell of the cells, of (the sum, for each other of the spares, of (the other plus the cell plus (1 if there is a third of the cells such that the third is greater than the other, otherwise 0)))) is at most 900.
");
    assert!(
        nested.contains("total += sum_1(&this.spares, this, cell);"),
        "{nested}"
    );
    let chosen = lib("Rule \"chosen\" for a Tray:
  ((the amount plus the number of the spares if the number of the cells is greater than the number of the spares, otherwise 7) if (the number of the cells plus 1 if the amount is greater than the number of the spares, otherwise the amount) is greater than 3, otherwise 0) is at most 900.
");
    assert!(
        chosen.contains("if choice_1(cells, spares, amount) > 3 {"),
        "{chosen}"
    );
    let asked = lib("Query low cells for a Tray:
  each cell of the cells such that there is a spare of the spares such that the spare is equal to the cell.
");
    assert!(
        asked.contains("fn any_int(&self, f: impl Fn(i32) -> bool) -> bool {"),
        "{asked}"
    );
}

/// A table written as a choice of many cases, or a sum of many values, is
/// no cycle.
#[test]
fn long_values_are_written() {
    let model = |rule: &str| {
        format!(
            "Model Deep, version 1.\n\nA Box has:\n  - size: integer from 0 to 100, initially 99\n\nRule \"deep\" for a Box:\n  {rule} is at most 900.\n"
        )
    };
    let cases: String = (0..40)
        .map(|n| format!("{n} if the size is equal to {n}, "))
        .collect();
    let out = generate_text(&model(&format!("({cases}otherwise 0)"))).unwrap();
    let lib = &out.files()["src/lib.rs"];
    assert_eq!(lib.matches("} else if size == ").count(), 39, "{lib}");
    let sum = format!("(the size{})", " plus 1".repeat(60));
    let out = generate_text(&model(&sum)).unwrap();
    let lib = &out.files()["src/lib.rs"];
    assert_eq!(lib.matches(" + 1").count(), 60, "{lib}");
}
