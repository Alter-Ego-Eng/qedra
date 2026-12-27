//! Cartridge API: the extension point for generators, in the spirit of
//! AndroMDA cartridges. One crate per language/stack under `crates/cartridges/`,
//! registered explicitly in `qed-codegen` (no dynamic loading, so output stays
//! deterministic and auditable).

pub mod bounded;
pub mod contained;
pub mod data_types;
pub mod doc;
pub mod intervals;
pub mod pattern;
pub mod procedure;
pub mod python_layout;
pub mod rewrite;
pub mod rust;
pub mod rust_layout;
pub mod structure;
pub mod targets;
pub mod yaml;

use std::collections::BTreeMap;
use std::fmt;

use qed_model::ir::{Model, Sensitivity};
use qed_model::psm::Platform;

/// What a cartridge receives: the domain model (PIM) and, for deployment
/// profiles, its platform-specific model (PSM), which holds every platform
/// decision. The `self` cartridge works on a metamodel alone.
pub struct Input<'a> {
    pub model: &'a Model,
    pub profile: &'a str,
    pub platform: Option<&'a Platform>,
    /// Every cartridge the profile runs, in order, so that a deployment
    /// cartridge can find the service it deploys (for example `rust-axum`).
    pub cartridges: &'a [String],
    /// The models this model uses (step 32a), when a cartridge generates
    /// each model on its own (the self cartridge); empty when the model
    /// was composed with them before generation.
    pub used: &'a [Model],
    /// The profile as read from `profiles/NAME.toml`, for a cartridge with
    /// settings of its own (`[mcp]` for `python-mcp`); none when a model is
    /// generated without one (tests).
    pub settings: Option<&'a qed_mda::Profile>,
}

impl Input<'_> {
    /// The PSM, or an error for cartridges that need one.
    pub fn platform(&self) -> Result<&Platform, CartridgeError> {
        self.platform.ok_or(CartridgeError::NotImplemented(
            "this cartridge needs a deployment profile (with a platform model)",
        ))
    }
}

/// Collects generated files in memory, ordered by path, before anything is
/// written to disk. Emitting the same path twice is an error.
#[derive(Debug, Default)]
pub struct Emitter {
    files: BTreeMap<String, String>,
}

impl Emitter {
    pub fn emit(
        &mut self,
        path: impl Into<String>,
        contents: impl Into<String>,
    ) -> Result<(), CartridgeError> {
        let path = path.into();
        if self.files.contains_key(&path) {
            return Err(CartridgeError::DuplicatePath(path));
        }
        self.files.insert(path, contents.into());
        Ok(())
    }

    /// Generated files, ordered by relative path.
    pub fn files(&self) -> &BTreeMap<String, String> {
        &self.files
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CartridgeError {
    DuplicatePath(String),
    Unsupported {
        element: String,
        reason: String,
    },
    NotImplemented(&'static str),
    /// A model transformation written in qed failed: a defect of the
    /// transformation, never of the model.
    Transformation(String),
}

impl fmt::Display for CartridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicatePath(p) => write!(f, "file emitted twice: {p}"),
            Self::Unsupported { element, reason } => write!(f, "{element}: unsupported: {reason}"),
            Self::NotImplemented(what) => write!(f, "not implemented yet: {what}"),
            Self::Transformation(e) => write!(f, "transformation: {e}"),
        }
    }
}

impl std::error::Error for CartridgeError {}

/// A generator for one language/stack or deployment target.
pub trait Cartridge {
    /// Stable identifier, e.g. `rust-axum`, `deploy-k8s`, `self`.
    fn id(&self) -> &'static str;
    /// Cartridge version, recorded in `MANIFEST.json`.
    fn version(&self) -> &'static str;
    /// Profiles this cartridge can generate for, e.g. `["local", "cloud"]`.
    fn profiles(&self) -> &'static [&'static str];
    /// Generate artifacts. Must be a pure function of `input`. Called
    /// through [`Cartridge::run`], which refuses what must not be generated.
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError>;

    /// The marks of a value (`, personal data`, `, secret`) whose promises
    /// the generated code keeps: personal data out of logs, traces and
    /// errors, a secret also never given back and stored only as a hash.
    /// None by default: a mark a generator does not know is a refusal, never
    /// a value treated as any other.
    fn protects(&self) -> &'static [Sensitivity] {
        &[]
    }

    /// [`Cartridge::generate`], unless the model marks a value this
    /// cartridge does not protect.
    fn run(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        match unprotected(input.model, self.protects(), self.id()) {
            Some(e) => Err(e),
            None => self.generate(input, out),
        }
    }
}

/// The first value of `model` marked with a promise that the code of the
/// cartridge `id`, which protects these marks, does not keep, as a refusal.
pub fn unprotected(model: &Model, protects: &[Sensitivity], id: &str) -> Option<CartridgeError> {
    let attributes = model.classes.iter().flat_map(|c| &c.attrs);
    let marked = attributes.map(|a| (&a.id, &a.sensitivity)).chain(
        qed_model::kinds::sited_parameters(model).map(|(element, p)| (element, &p.sensitivity)),
    );
    for (element, mark) in marked {
        let Some(mark) = mark.as_ref().filter(|m| !protects.contains(m)) else {
            continue;
        };
        let what = match mark {
            Sensitivity::Personal => "personal data",
            Sensitivity::Secret => "a secret",
        };
        return Some(CartridgeError::Unsupported {
            element: element.clone(),
            reason: format!("it is {what}, which the code of `{id}` does not protect yet"),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emitter_orders_by_path_and_rejects_duplicates() {
        let mut e = Emitter::default();
        e.emit("b.rs", "b").unwrap();
        e.emit("a.rs", "a").unwrap();
        assert_eq!(e.files().keys().collect::<Vec<_>>(), ["a.rs", "b.rs"]);
        assert_eq!(
            e.emit("a.rs", "again"),
            Err(CartridgeError::DuplicatePath("a.rs".into()))
        );
    }
}
