//! A metamodel in packages (step 32b): a package held by value is imported
//! (Rust `pub use`, Lean `import` and `export`); one named only by reference
//! is not, so packages may refer to each other while imports form no cycle.

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_self::SelfCartridge;
use qed_model::tuml::workspace;

const CORE: &str = "Model Core, version 1, uses Exprs.

An Attribute has:
  - id: identifier
  - initial: optional Expr
";

const EXPRS: &str = "Model Exprs, version 1, uses Core.

An Op is one of: Add, Sub.

An Expr is abstract.

A Ref is a kind of Expr and has:
  - attr: reference to Attribute

A Lit is a kind of Expr and has:
  - value: integer from 0 to 9
";

fn generate(file: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let used = workspace::used_models(file).unwrap();
    let model = workspace::parse_file(file).unwrap();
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
    out.files().clone()
}

#[test]
fn packages_import_what_they_hold_by_value() {
    let dir = std::env::temp_dir().join(format!("qed-packages-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("core.tuml"), CORE).unwrap();
    std::fs::write(dir.join("exprs.tuml"), EXPRS).unwrap();
    let core = generate(&dir.join("core.tuml"));
    let exprs = generate(&dir.join("exprs.tuml"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(core["rust/core.rs"].contains("pub use super::exprs::*;\n"));
    let lean = &core["lean/QedSelf/Core.lean"];
    assert!(lean.contains("import QedSelf.Exprs\n"), "{lean}");
    assert!(
        lean.contains("export Qed.Exprs (Id Decimal Op Expr)\n"),
        "{lean}"
    );
    // Exprs names attributes by reference only: no import back.
    assert!(!exprs["rust/exprs.rs"].contains("pub use"));
    assert!(!exprs["lean/QedSelf/Exprs.lean"].contains("import QedSelf.Core"));
    assert!(exprs["rust/exprs.rs"].contains("attr: Id"));
}
