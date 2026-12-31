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
mod tests;
