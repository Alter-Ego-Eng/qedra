//! Cartridge registry. Cartridges are linked in explicitly, in a fixed order.

use qed_cartridge_api::Cartridge;

/// All cartridges known to this build of qed, in registry order.
pub fn registry() -> Vec<Box<dyn Cartridge>> {
    vec![
        Box::new(qed_cartridge_self::SelfCartridge),
        Box::new(qed_cartridge_sql_postgres::SqlPostgres),
        Box::new(qed_cartridge_rust_axum::RustAxum),
        Box::new(qed_cartridge_deploy_compose::DeployCompose),
        Box::new(qed_cartridge_deploy_k8s::DeployK8s),
        Box::new(qed_cartridge_c_embedded::CEmbedded),
        Box::new(qed_cartridge_verilog::Verilog),
        Box::new(qed_cartridge_rust_no_std::RustNoStd),
        Box::new(qed_cartridge_wasm_component::WasmComponent),
        Box::new(qed_cartridge_python_mcp::PythonMcp),
        Box::new(qed_cartridge_python_firestore::PythonFirestore),
        Box::new(qed_cartridge_python_types::PythonTypes),
        Box::new(qed_cartridge_typescript_types::TypeScriptTypes),
        Box::new(qed_cartridge_web_app::WebApp),
    ]
}

/// Find a cartridge by id.
pub fn find(id: &str) -> Option<Box<dyn Cartridge>> {
    registry().into_iter().find(|c| c.id() == id)
}

#[cfg(test)]
mod tests {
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
}
