//! The `wasm-component` cartridge: deterministic output matching the
//! committed files, WIT names, and the dependency on the `no_std` core. The
//! component is built and run in wasmtime by `scripts/check-wasm.sh`.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_wasm_component::{WasmComponent, kebab};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn generate_with(text: &str, cartridges: &[&str]) -> Result<Emitter, CartridgeError> {
    let model = qed_model::tuml::parse(text).unwrap();
    let cartridges: Vec<String> = cartridges.iter().map(|c| c.to_string()).collect();
    let mut out = Emitter::default();
    WasmComponent.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "wasm",
            platform: None,
            cartridges: &cartridges,
            settings: None,
        },
        &mut out,
    )?;
    Ok(out)
}

fn generate(text: &str) -> Emitter {
    generate_with(text, &["rust-no-std", "wasm-component"]).unwrap()
}

#[test]
fn output_is_deterministic_and_committed() {
    let text = std::fs::read_to_string(root().join("model/domain/pump.tuml")).unwrap();
    let a = generate(&text);
    assert_eq!(a.files(), generate(&text).files());
    assert_eq!(
        a.files().keys().collect::<Vec<_>>(),
        [".gitignore", "Cargo.toml", "src/lib.rs", "wit/pump.wit"]
    );
    for (name, body) in a.files() {
        let path = format!("generated/wasm/pump/wasm-component/{name}");
        let committed = std::fs::read_to_string(root().join(&path)).unwrap();
        assert_eq!(&committed, body, "{path} is stale: run `qed gen wasm`");
    }
}

#[test]
fn wit_names_are_kebab_case_and_keywords_escaped() {
    assert_eq!(kebab("alarmCount"), "alarm-count");
    assert_eq!(kebab("AirInLine"), "air-in-line");
    let out = generate(
        "Model Probe, version 2.\n\nA Probe has:\n  - flags: integer from 0 to 9, initially 0\n  - in range: boolean, initially true\n",
    );
    let wit = &out.files()["wit/probe.wit"];
    assert!(wit.contains("package qed:probe@2.0.0;"), "{wit}");
    assert!(wit.contains("        %flags: func() -> u8;"), "{wit}");
    assert!(wit.contains("        in-range: func() -> bool;"), "{wit}");
    assert!(
        wit.contains("world probe-component {\n    export model;\n}"),
        "{wit}"
    );
    let lib = &out.files()["src/lib.rs"];
    assert!(lib.contains("#![no_std]"), "{lib}");
    assert!(out.files()["Cargo.toml"].contains("probe-model = { path = \"../rust-no-std\" }"));
}

#[test]
fn the_core_cartridge_is_required() {
    let text = "Model M, version 1.\n\nA Box has:\n  - lit: boolean, initially true\n";
    match generate_with(text, &["wasm-component"]) {
        Err(CartridgeError::Unsupported { reason, .. }) => {
            assert!(reason.contains("rust-no-std"), "{reason}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn queries_are_methods_of_their_resource() {
    let text = std::fs::read_to_string(root().join("model/domain/sampler.tuml")).unwrap();
    let out = generate(&text);
    let wit = &out.files()["wit/sampler.wit"];
    assert!(
        wit.contains("high-readings: func(floor: s32) -> result<list<u16>, refusal>;"),
        "{wit}"
    );
    let rs = &out.files()["src/lib.rs"];
    assert!(
        rs.contains("fn high_readings(&self, floor: i32) -> Result<Vec<u16>, Refusal> {"),
        "{rs}"
    );
    // Without a ranged parameter, the list itself.
    let unranged = text.replace(
        "Query high readings for a Sampler with floor (integer from 0 to 1000):\n  each reading of the readings such that the reading is greater than the floor.",
        "Query high readings for a Sampler:\n  each reading of the readings such that the reading is greater than 500.",
    );
    assert_ne!(unranged, text);
    let out = generate(&unranged);
    assert!(
        out.files()["wit/sampler.wit"].contains("high-readings: func() -> list<u16>;"),
        "{}",
        out.files()["wit/sampler.wit"]
    );
}

#[test]
fn times_are_refused_with_the_reason() {
    let text = "Model M, version 1.\n\nA Box has:\n  - opened: moment\n";
    match generate_with(text, &["rust-no-std", "wasm-component"]) {
        Err(CartridgeError::Unsupported { element, reason }) => {
            assert_eq!(element, "Box.opened");
            assert!(reason.contains("is a moment or a date"), "{reason}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}
