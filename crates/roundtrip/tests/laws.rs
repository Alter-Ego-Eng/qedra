//! The lens laws of the lift, on every domain model and every profile that
//! generates from it:
//!
//! - GetPut: the generated code lifts to no patch.
//! - PutGet: when the code is edited as if the model had changed (every
//!   number one up, every name of an attribute or state changed), the lift
//!   finds a patch, the patch applies, and regenerating from the patched
//!   model gives the edited code exactly.

use qed_cartridge_api::{Emitter, Input};
use qed_model::ir::Model;
use qed_model::tuml;
use qed_roundtrip::{Files, Lifted, canonical, lift};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn profile(name: &str) -> qed_mda::Profile {
    let text = std::fs::read_to_string(format!("{ROOT}/profiles/{name}.toml")).unwrap();
    qed_mda::Profile::parse(&text).unwrap()
}

fn generator(p: &qed_mda::Profile) -> impl Fn(&Model) -> Result<Files, String> + '_ {
    move |model: &Model| {
        let platform = match &p.deployment {
            Some(_) => Some(qed_mda::lower(model, p).map_err(|e| e.to_string())?),
            None => None,
        };
        let mut files = Files::new();
        for id in &p.cartridges {
            let c = qed_codegen::find(id).ok_or("no cartridge")?;
            let mut out = Emitter::default();
            c.generate(
                &Input {
                    used: &[],
                    model,
                    profile: &p.name,
                    platform: platform.as_ref(),
                    cartridges: &p.cartridges,
                    settings: None,
                },
                &mut out,
            )
            .map_err(|e| e.to_string())?;
            for (path, text) in out.files() {
                files.insert(format!("{id}/{path}"), text.clone());
            }
        }
        Ok(files)
    }
}

/// The domain models and the profiles that generate from each.
fn cases() -> Vec<(&'static str, &'static str)> {
    vec![
        ("pump", "embedded"),
        ("pump", "hardware"),
        ("pump", "wasm"),
        ("probe", "embedded"),
        ("sampler", "embedded"),
        ("shop", "local"),
    ]
}

fn model_text(name: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/model/domain/{name}.tuml")).unwrap()
}

#[test]
fn get_put_generated_code_lifts_to_no_patch() {
    for (m, p) in cases() {
        let p = profile(p);
        let generate = generator(&p);
        let text = model_text(m);
        let code = generate(&tuml::parse(&text).unwrap()).unwrap();
        assert_eq!(
            lift(&text, &generate, &code).unwrap(),
            Lifted::Unchanged,
            "{m} {}",
            p.name
        );
    }
}

/// Edits of the model text that a code edit may stand for.
fn mutations(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (a, b) in qed_roundtrip::diff::spans(text) {
        let t = &text[a..b];
        if let Ok(n) = t.parse::<u64>() {
            out.push(format!("{}{}{}", &text[..a], n + 1, &text[b..]));
        }
    }
    let model = tuml::parse(text).unwrap();
    let mut names = Vec::new();
    for c in &model.classes {
        for a in &c.attrs {
            names.push(a.name.clone());
        }
        for s in c.statemachine.iter().flat_map(|sm| &sm.states) {
            names.push(s.name.clone());
        }
    }
    for name in names {
        let renamed = format!("{name}x");
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        let mut s = String::new();
        let mut at = 0;
        for (i, _) in text.match_indices(&name) {
            let whole = !text[..i].chars().next_back().is_some_and(ident)
                && !text[i + name.len()..].chars().next().is_some_and(ident);
            if whole {
                s.push_str(&text[at..i]);
                s.push_str(&renamed);
                at = i + name.len();
            }
        }
        s.push_str(&text[at..]);
        out.push(s);
    }
    out
}

#[test]
fn put_get_edited_code_lifts_to_a_patch_that_regenerates_it() {
    let mut lifted = 0;
    let mut failures = Vec::new();
    for (m, p) in cases() {
        let p = profile(p);
        let generate = generator(&p);
        let text = canonical(&model_text(m)).unwrap();
        let base = generate(&tuml::parse(&text).unwrap()).unwrap();
        for changed in mutations(&text) {
            let Some(changed) = canonical(&changed) else {
                continue;
            };
            if qed_roundtrip::patch_between(&text, &changed).is_err() {
                continue;
            }
            let Ok(code) = generate(&tuml::parse(&changed).unwrap()) else {
                continue;
            };
            if code == base {
                continue;
            }
            match lift(&text, &generate, &code).unwrap() {
                Lifted::Patch {
                    patch, propagated, ..
                } => {
                    let applied = tuml::apply(&text, &patch).unwrap();
                    assert_eq!(generate(&applied).unwrap(), code, "{m} {}: {patch}", p.name);
                    assert!(propagated.is_empty());
                    lifted += 1;
                }
                other => failures.push(format!(
                    "{m} {}: {}\n{:?}",
                    p.name,
                    first_change(&text, &changed),
                    other
                )),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} lifted, {} not:\n{}",
        lifted,
        failures.len(),
        failures.join("\n\n")
    );
    assert!(lifted > 100, "only {lifted} edits lifted");
}

fn first_change(a: &str, b: &str) -> String {
    a.lines()
        .zip(b.lines())
        .find(|(x, y)| x != y)
        .map(|(x, y)| format!("{x:?} -> {y:?}"))
        .unwrap_or_default()
}

/// Apply one hunk to the generated files: a person edits one place.
fn edit_one(files: &Files, h: &qed_roundtrip::Hunk) -> Files {
    let mut out = files.clone();
    let text = &files[&h.file];
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = h.old_line - 1;
    lines.splice(at..at + h.old.len(), h.new.iter().cloned());
    let mut joined = lines.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    out.insert(h.file.clone(), joined);
    out
}

#[test]
fn put_get_an_edit_in_one_place_is_lifted_and_propagated() {
    let (mut lifted, mut propagated_total) = (0, 0);
    let mut failures = Vec::new();
    for (m, p) in cases() {
        let p = profile(p);
        let generate = generator(&p);
        let text = canonical(&model_text(m)).unwrap();
        let base = generate(&tuml::parse(&text).unwrap()).unwrap();
        for changed in mutations(&text) {
            let Some(changed) = canonical(&changed) else {
                continue;
            };
            if qed_roundtrip::patch_between(&text, &changed).is_err() {
                continue;
            }
            let Ok(code) = generate(&tuml::parse(&changed).unwrap()) else {
                continue;
            };
            let all = qed_roundtrip::hunks(&base, &code);
            // One place, in the last file: often C or Verilog, edited alone.
            let Some(h) = all.last() else { continue };
            let edited = edit_one(&base, h);
            match lift(&text, &generate, &edited).unwrap() {
                Lifted::Patch {
                    patch, propagated, ..
                } => {
                    let regenerated = generate(&tuml::apply(&text, &patch).unwrap()).unwrap();
                    assert!(
                        regenerated[&h.file].contains(&h.new.join("\n")),
                        "{m} {}: {patch}",
                        p.name
                    );
                    propagated_total += propagated.len();
                    lifted += 1;
                }
                other => failures.push(format!("{m} {}: {h:?}\n{other:?}", p.name)),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{lifted} lifted, {} not:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    assert!(
        lifted > 100 && propagated_total > 0,
        "{lifted} lifted, {propagated_total} propagated"
    );
}
