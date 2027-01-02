//! A store generated from a text of a model, as `qed gen firestore` does, and
//! the reason it is refused.
#![allow(dead_code)]

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_python_firestore::PythonFirestore;
use std::path::Path;

pub fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

pub fn profile(text: &str) -> qed_mda::Profile {
    qed_mda::Profile::parse(text).unwrap()
}

pub fn shipped() -> qed_mda::Profile {
    profile(&std::fs::read_to_string(root().join("profiles/firestore.toml")).unwrap())
}

pub fn generate_with(
    text: &str,
    settings: Option<&qed_mda::Profile>,
) -> Result<Emitter, CartridgeError> {
    // As `qed gen` gives it: lowered.
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(text).unwrap());
    let mut out = Emitter::default();
    PythonFirestore.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "firestore",
            platform: None,
            cartridges: &["python-firestore".to_string()],
            settings,
        },
        &mut out,
    )?;
    Ok(out)
}

pub fn file(out: &Emitter, name: &str) -> String {
    out.files()[name].clone()
}

pub const BASE: &str = "name = \"firestore\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n";

pub fn refusal(model: &str, settings: &str) -> String {
    let p = profile(&format!("{BASE}{settings}"));
    match generate_with(model, Some(&p)) {
        Err(CartridgeError::Unsupported { reason, .. }) => reason,
        other => panic!(
            "expected a refusal, got {:?}",
            other.map(|e| e.files().len())
        ),
    }
}
