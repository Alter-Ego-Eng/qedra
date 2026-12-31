use super::*;
use qed_cartridge_api::{CartridgeError, Emitter, Input};
use qed_model::ir::Sensitivity;

/// A mark a cartridge does not protect is refused before anything is
/// generated, whatever the cartridge does with the model.
#[test]
fn a_marked_value_is_protected_or_refused() {
    const TEXT: &str = "text of at most 9 characters";
    let boxed = format!("Model M, version 1.\n\nA Box has:\n  - code: {TEXT}");
    for (text, mark, sensitivity, marked) in [
        (
            format!("{boxed}, personal data\n"),
            "personal data",
            Sensitivity::Personal,
            "Box.code",
        ),
        (
            format!("{boxed}, secret\n"),
            "secret",
            Sensitivity::Secret,
            "Box.code",
        ),
        // A parameter, marked by its kind (step 59).
        (
            format!("{boxed}\n\nOperation find with wanted (email address) gives {TEXT}.\n"),
            "personal data",
            Sensitivity::Personal,
            "find",
        ),
    ] {
        let model = qed_model::tuml::parse(&text).unwrap();
        for c in registry() {
            if c.protects().contains(&sensitivity) {
                continue;
            }
            let input = Input {
                used: &[],
                model: &model,
                profile: "local",
                platform: None,
                cartridges: &[],
                settings: None,
            };
            let mut out = Emitter::default();
            let refused = c.run(&input, &mut out);
            let Err(CartridgeError::Unsupported { element, reason }) = refused else {
                panic!("{} generates a value marked {mark}", c.id());
            };
            assert_eq!(element, marked);
            assert!(reason.contains("does not protect"), "{reason}");
            assert!(out.files().is_empty());
        }
    }
    // Those that keep a secret: by a hash, or by seeing no value.
    let keeps: Vec<&str> = registry()
        .iter()
        .filter(|c| c.protects().contains(&Sensitivity::Secret))
        .map(|c| c.id())
        .collect();
    assert_eq!(
        keeps,
        ["sql-postgres", "rust-axum", "deploy-compose", "deploy-k8s"]
    );
}
