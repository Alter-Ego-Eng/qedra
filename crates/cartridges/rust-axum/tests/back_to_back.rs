//! Back to back (step 56c): the services the transformation
//! `model/transformations/rust-store.tuml` has a part in are, byte for byte,
//! those recorded when it replaced the hand-written printer of their tables.
//! The 294 services of the repository's models were compared with what that
//! printer wrote on 2027-01-02: the same, but for lines it had left as
//! rustfmt would not, which are now as rustfmt writes them. What they are is
//! recorded in `back_to_back.txt`, one line a model and profile: a digest of
//! the model's text, the profile, a digest of its service, then where the
//! model was.
//!
//! A model whose text changed since has no record and is not compared. A
//! change meant to change a service is recorded again with `QED_BLESS=1`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_rust_axum::RustAxum;
use qed_mda::Profile;
use qed_model::ir::Model;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const RECORD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/back_to_back.txt");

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

fn find(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            find(&p, out);
        } else if p.extension().is_some_and(|x| x == "tuml") {
            out.push(p);
        }
    }
}

/// The digest of the service of a model under a profile, if it has one.
fn service(model: &Model, name: &str, profile: &Profile) -> Option<String> {
    let platform = qed_mda::lower(model, profile).ok()?;
    let mut out = Emitter::default();
    let input = Input {
        used: &[],
        model,
        profile: name,
        platform: Some(&platform),
        cartridges: &["rust-axum".to_string()],
        settings: None,
    };
    RustAxum.generate(&input, &mut out).ok()?;
    let files = out.files().iter();
    let text: String = files.map(|(n, body)| format!("{n}\n{body}")).collect();
    Some(digest(&text))
}

#[test]
fn the_services_are_those_recorded() {
    let bless = std::env::var_os("QED_BLESS").is_some();
    let mut record: BTreeMap<(String, String), String> = BTreeMap::new();
    if !bless {
        for l in std::fs::read_to_string(RECORD).unwrap().lines() {
            let mut w = l.split(' ').map(str::to_string);
            let (model, profile) = (w.next().unwrap(), w.next().unwrap());
            record.insert((model, profile), w.next().unwrap());
        }
    }
    let profiles = ["local", "cloud"].map(|name| {
        let toml = std::fs::read_to_string(format!("{ROOT}/profiles/{name}.toml")).unwrap();
        (name, Profile::parse(&toml).unwrap())
    });
    let mut files = Vec::new();
    for dir in ["model", "crates", "examples", "bench"] {
        find(&Path::new(ROOT).join(dir), &mut files);
    }
    files.sort();
    let (mut lines, mut seen) = (BTreeMap::new(), BTreeSet::new());
    let mut compared = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let id = digest(&text);
        let recorded = |name: &str| record.contains_key(&(id.clone(), name.to_string()));
        if !seen.insert(id.clone()) || !bless && !profiles.iter().any(|(n, _)| recorded(n)) {
            continue;
        }
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        let model = qed_model::lowering::lower(&model);
        let at = path.strip_prefix(ROOT).unwrap().display().to_string();
        for (name, profile) in &profiles {
            let key = (id.clone(), (*name).to_string());
            let now = service(&model, name, profile);
            if bless {
                lines.extend(now.map(|now| (key, format!("{now} {at}"))));
            } else if let Some(was) = record.get(&key) {
                assert_eq!(
                    now.as_ref(),
                    Some(was),
                    "{at}, profile {name}: the service differs from the record"
                );
                compared += 1;
            }
        }
    }
    if bless {
        let text: String = lines
            .into_iter()
            .map(|((model, profile), rest)| format!("{model} {profile} {rest}\n"))
            .collect();
        std::fs::write(RECORD, text).unwrap();
        return;
    }
    assert!(compared >= 200, "only {compared} compared");
}
