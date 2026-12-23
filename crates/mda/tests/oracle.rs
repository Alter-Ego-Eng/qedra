//! The lowering written in qed (`model/transformations/lowering.tuml`,
//! run by [`qed_mda::lower`]) agrees with the Rust lowering
//! ([`qed_mda::oracle::lower`]), its oracle: on every model of the
//! repository and both service profiles it makes the same platform, or
//! refuses it with the Rust's reason among its own; and so on profiles and
//! models with seeded faults. Its text is in canonical form.

use std::path::{Path, PathBuf};

use qed_model::ir::Model;
use qed_model::tuml;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap()
}

fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            models(&p, out);
        } else if p.extension().is_some_and(|x| x == "tuml") {
            out.push(p);
        }
    }
}

/// Whether the two lowerings agree on a model (as generators read it) and
/// a profile; the difference otherwise.
fn agrees(model: &Model, profile: &qed_mda::Profile) -> Result<(), String> {
    let model = qed_model::lowering::lower(model);
    match (
        qed_mda::oracle::lower(&model, profile),
        qed_mda::lower(&model, profile),
    ) {
        (Ok(rust), Ok(qed)) if rust == qed => Ok(()),
        (Ok(rust), Ok(qed)) => Err(format!("different platforms:\n{rust:?}\n{qed:?}")),
        (Err(e), Err(refusals)) => {
            if refusals.to_string().lines().any(|l| l == e.to_string()) {
                Ok(())
            } else {
                Err(format!("the Rust refuses \"{e}\", qed:\n{refusals}"))
            }
        }
        (Ok(_), Err(refusals)) => Err(format!("only qed refuses:\n{refusals}")),
        (Err(e), Ok(_)) => Err(format!("only the Rust refuses: {e}")),
    }
}

fn rust_refuses(model: &Model, p: &qed_mda::Profile) -> bool {
    qed_mda::oracle::lower(&qed_model::lowering::lower(model), p).is_err()
}

fn profile(name: &str) -> qed_mda::Profile {
    qed_mda::Profile::parse(&read(&format!("profiles/{name}.toml"))).unwrap()
}

#[test]
fn the_lowering_agrees_with_the_rust_on_every_model() {
    let mut files = Vec::new();
    for dir in ["model/domain", "model/fixtures", "model/sessions"] {
        models(&Path::new(ROOT).join(dir), &mut files);
    }
    let (mut lowered, mut refused, mut wrong) = (0, 0, Vec::new());
    for f in &files {
        let Ok(model) = tuml::parse(&std::fs::read_to_string(f).unwrap()) else {
            continue;
        };
        // A package of another model (`A Class is defined in Qed.`, a copy
        // kept by a session of qed's own metamodel) is lowered with it.
        if model.declared.iter().any(|d| d.model.is_some()) {
            continue;
        }
        for p in [profile("local"), profile("cloud")] {
            let ok = !rust_refuses(&model, &p);
            match agrees(&model, &p) {
                Ok(()) if ok => lowered += 1,
                Ok(()) => refused += 1,
                Err(e) => wrong.push(format!("{} ({}): {e}", f.display(), p.name)),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    // Most models lower; models of qed itself are refused (lists without a
    // maximum, attributes named `id`).
    assert!(
        lowered >= 20 && refused >= 10,
        "{lowered} lowered, {refused} refused"
    );
}

#[test]
fn faulty_profiles_are_refused_alike() {
    let shop = tuml::parse(&read("model/domain/shop.tuml")).unwrap();
    let cloud = read("profiles/cloud.toml");
    let faults = [
        ("min_replicas = 2", "min_replicas = 0"),
        ("min_replicas = 2", "min_replicas = 11"),
        ("target_cpu_percent = 70", "target_cpu_percent = 0"),
        ("target_cpu_percent = 70", "target_cpu_percent = 101"),
        ("cpu_millicores = 250\n", ""),
        ("cpu_millicores = 250", "cpu_millicores = 0"),
        ("memory_mebibytes = 256", "memory_mebibytes = 0"),
        ("service_port = 8080", "service_port = 0"),
        ("service_port = 8080", "service_port = 70000"),
    ];
    for (from, to) in faults {
        assert!(cloud.contains(from), "{from}");
        let p = qed_mda::Profile::parse(&cloud.replacen(from, to, 1)).unwrap();
        assert!(rust_refuses(&shop, &p), "{to} is accepted");
        agrees(&shop, &p).unwrap_or_else(|e| panic!("{to}: {e}"));
    }
    // A profile without the sections of services (as `embedded`).
    let p = profile("embedded");
    assert!(rust_refuses(&shop, &p));
    agrees(&shop, &p).unwrap();
}

#[test]
fn faulty_models_are_refused_alike() {
    let models = [
        // An operation path twice: `Box` and `Boxe` share `/api/boxes`.
        "Model Store, version 1.\n\nA Box has:\n  - label: text\n\nA Boxe has:\n  - label: text\n",
        // A join table with the name of a table.
        "Model Store, version 1.\n\nA Tag has:\n  - label: text\n\nAn Order has:\n  - tags: list of references to Tag\n\nAn OrderTags has:\n  - label: text\n",
        // A query of an abstract class.
        "Model Store, version 1.\n\nAn Item is abstract and has:\n  - price: integer from 0 to 100\n\nA Book is a kind of Item and has:\n  - title: text\n\nQuery cheap items:\n  each Item such that the price is less than 10.\n",
    ];
    for text in models {
        let model = tuml::parse(text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        let p = profile("local");
        assert!(rust_refuses(&model, &p), "accepted:\n{text}");
        agrees(&model, &p).unwrap_or_else(|e| panic!("{e}\n{text}"));
    }
}

#[test]
fn the_lowering_is_in_canonical_form() {
    let text = read("model/transformations/lowering.tuml");
    let t = tuml::transformation::parse(&text).unwrap();
    let printed = tuml::transformation::print(&t);
    if printed != text {
        let at = printed
            .lines()
            .zip(text.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "line {}:\n{:?}\n{:?}",
            at + 1,
            printed.lines().nth(at),
            text.lines().nth(at)
        );
    }
}
