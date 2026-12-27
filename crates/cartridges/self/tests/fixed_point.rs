//! Stage S1 of self-hosting: generating qed's metamodels from model/self/
//! (the IR in `qed.tuml` and its packages, step 32b, and the other
//! metamodels) must reproduce the committed generated/self/ byte for byte.

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_self::SelfCartridge;
use qed_model::tuml::workspace;

#[test]
fn generated_self_is_a_fixed_point() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let profile = std::fs::read_to_string(format!("{root}/profiles/self.toml")).unwrap();
    let models: Vec<&str> = profile
        .split('"')
        .filter(|s| s.starts_with("model/self/") && s.ends_with(".tuml"))
        .collect();
    assert!(models.contains(&"model/self/qed.tuml"));
    assert!(models.contains(&"model/self/expressions.tuml"));
    for rel in models {
        let file = std::path::PathBuf::from(format!("{root}/{rel}"));
        let used = workspace::used_models(&file).unwrap();
        // As `qed gen` reads it: calls of library operations expanded.
        let model = qed_model::lowering::lower(&workspace::parse_file(&file).unwrap());
        let mut out = Emitter::default();
        SelfCartridge
            .generate(
                &Input {
                    used: &used,
                    model: &model,
                    profile: "self",
                    platform: None,
                    cartridges: &[],
                    settings: None,
                },
                &mut out,
            )
            .unwrap();
        // The Rust and the Lean of each metamodel; with the sentences,
        // their printer and the transformation that makes them, compiled
        // (step 56a); with transformations and patches, their printer;
        // with the sentences, patches, transformations, questions and answers,
        // their parser too (steps 56b, 55), and with patches those of refusals; with the library, its operations,
        // its reference and the files of its bindings, three for Python and
        // four for Node (step 60).
        let expected = match model.name.as_str() {
            "Library" => 11,
            "Sentences" => 5,
            "Patches" => 6,
            "Transformation" | "Questions" | "Answers" => 4,
            _ => 2,
        };
        assert_eq!(out.files().len(), expected, "{rel}");
        for (path, contents) in out.files() {
            let committed =
                std::fs::read_to_string(format!("{root}/generated/self/{path}")).unwrap();
            assert!(
                committed == *contents,
                "generated/self/{path} is not a fixed point: run `qed gen self`"
            );
        }
    }
}
