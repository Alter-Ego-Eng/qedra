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
