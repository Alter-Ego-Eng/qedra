//! Back to back (step 56c): the files the transformations
//! `model/transformations/python-firestore.tuml` and `firestore.tuml` make
//! are, byte for byte, those the hand-written printers they replaced wrote.
//! The two were compared in one process on every store of `corpus`, then the
//! printers were retired on 2026-12-27; what they wrote is recorded in
//! `back_to_back.txt`, one line a model and profile: a digest of the model's
//! text, the profile, a digest of its stores (or of what refuses them), then
//! where the model was.
//!
//! A model whose text changed since has no record and is not compared. A
//! change meant to change a store is recorded again with `QED_BLESS=1`.

mod corpus;

use std::collections::BTreeMap;

use corpus::{Keys, PROFILES, grown, models, profile, root};
use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_python_firestore::PythonFirestore;
use qed_model::ir::Model;

const RECORD: &str = "crates/cartridges/python-firestore/tests/back_to_back.txt";

/// FNV-1a, 64 bits: enough to tell two texts apart, and the same on every
/// platform.
fn digest(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The files of the store of a model under a profile, or what refuses it.
fn store(model: &Model, settings: &str, keys: Keys) -> Result<String, String> {
    let model = qed_model::lowering::lower(model);
    let profile = profile(&model, settings, keys);
    let mut out = Emitter::default();
    let input = Input {
        used: &[],
        model: &model,
        profile: "firestore",
        platform: None,
        cartridges: &["python-firestore".to_string()],
        settings: Some(&profile),
    };
    PythonFirestore
        .generate(&input, &mut out)
        .map_err(|e| e.to_string())?;
    let files = out.files().iter();
    Ok(files
        .map(|(name, body)| format!("{name}\n{body}"))
        .collect())
}

/// The digest of every store of a model under a profile and of every
/// refusal, and how many stores there are.
fn stores(model: &Model, settings: &str, keys: Keys) -> (String, usize) {
    let all: Vec<_> = grown(model)
        .iter()
        .map(|m| store(m, settings, keys))
        .collect();
    let made = all.iter().filter(|s| s.is_ok()).count();
    let text: String = all.into_iter().map(|s| s.unwrap_or_else(|e| e)).collect();
    (digest(&text), made)
}

#[test]
fn the_transformations_write_what_the_retired_printers_wrote() {
    let path = root().join(RECORD);
    let bless = std::env::var_os("QED_BLESS").is_some();
    let mut record: BTreeMap<(String, String), String> = BTreeMap::new();
    if !bless {
        for l in std::fs::read_to_string(&path).unwrap().lines() {
            let mut w = l.split(' ').map(str::to_string);
            let (model, profile) = (w.next().unwrap(), w.next().unwrap());
            record.insert((model, profile), w.next().unwrap());
        }
    }
    let mut lines = BTreeMap::new();
    let mut compared = 0;
    for (at, text) in models() {
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        for (name, settings, keys) in PROFILES {
            let key = (digest(&text), name.to_string());
            let was = record.get(&key);
            if !bless && was.is_none() {
                continue;
            }
            let (now, made) = stores(&model, settings, *keys);
            if bless {
                lines.insert(key, format!("{now} {at}"));
            } else {
                assert_eq!(
                    Some(&now),
                    was,
                    "{at}, profile {name}: the stores differ from the record"
                );
                compared += made;
            }
        }
    }
    if bless {
        let text: String = lines
            .into_iter()
            .map(|((model, profile), rest)| format!("{model} {profile} {rest}\n"))
            .collect();
        std::fs::write(&path, text).unwrap();
        return;
    }
    assert!(compared >= 1000, "only {compared} compared");
}
