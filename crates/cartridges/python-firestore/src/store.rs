//! What the transformation `model/transformations/document-store.tuml` makes
//! of the store (step 56c): the reading of the model, moved from this crate
//! to the transformation one part at a time. What it makes is checked
//! against the Python every store of the repository was recorded to give.

use std::sync::LazyLock;

use qed_cartridge_api::CartridgeError;
use qed_mda::Profile;
use qed_model::documentstore::DocumentStore;
use qed_model::ir::Model;
use qed_model::transformation::Transformation;
use qed_model::{metamodels, tuml};

static STORE: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!(
        "../../../../model/transformations/document-store.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/document-store.tuml: {e}"))
});

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("python-firestore: {e}"))
}

/// The store the transformation makes of a model under a profile.
pub(crate) fn made(model: &Model, profile: &Profile) -> Result<DocumentStore, CartridgeError> {
    let target = serde_json::to_value(qed_cartridge_api::targets::python()).map_err(fail)?;
    let value = qed_transform::run(
        &STORE,
        &[
            metamodels::qed(),
            metamodels::profile(),
            metamodels::target(),
        ],
        metamodels::document_store(),
        &[
            serde_json::to_value(model).map_err(fail)?,
            serde_json::to_value(profile.to_model()).map_err(fail)?,
            target,
        ],
    )
    .map_err(CartridgeError::Transformation)?;
    serde_json::from_value(value).map_err(fail)
}
