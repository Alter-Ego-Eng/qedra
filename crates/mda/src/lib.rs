//! MDA lowering: a platform-independent domain model (PIM, the IR) and a
//! target profile become a platform-specific model (PSM, [`qed_model::psm`]).
//!
//! The lowering is a pure, deterministic function, organised as passes:
//! 1. storage: tables, columns, keys and check constraints;
//! 2. API: one resource per concrete class, one operation per state machine
//!    event, and a health check;
//! 3. security: authentication on every operation but the health check,
//!    TLS, network policy and secret references;
//! 4. observability: logs, traces and metrics, and a span name per operation;
//! 5. scaling and deployment: replicas and the running components.
//!
//! Platform decisions are taken here, once; cartridges only print the PSM.
//!
//! The passes are written in qed (`model/transformations/lowering.tuml`),
//! which [`lower`] runs; [`oracle`] is the same lowering written in Rust,
//! kept back to back with it by the tests on every model of the repository.

pub mod firestore;
pub mod oracle;
pub mod outside;
pub mod profile;
pub use profile::Profile;
pub use qed_model::naming::{plural, snake};

use std::fmt;
use std::sync::LazyLock;

use qed_model::ir::Model;
use qed_model::metamodels;
use qed_model::psm::Platform;
use qed_model::transformation::Transformation;

/// One reason the platform cannot hold the model, or the profile is unfit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The model element (or `profile <name>`) at fault.
    pub element: String,
    pub message: String,
}

/// Every reason lowering refuses a model with a profile, in the order the
/// transformation reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerError {
    pub problems: Vec<Problem>,
}

impl fmt::Display for LowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines: Vec<String> = self
            .problems
            .iter()
            .map(|p| format!("{}: {}", p.element, p.message))
            .collect();
        f.write_str(&lines.join("\n"))
    }
}

impl std::error::Error for LowerError {}

static LOWERING: LazyLock<Transformation> = LazyLock::new(|| {
    qed_model::tuml::transformation::parse(include_str!(
        "../../../model/transformations/lowering.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/lowering.tuml: {e}"))
});

/// Lower a domain model for a profile, by the lowering written in qed. The
/// model is assumed to pass the gate.
pub fn lower(model: &Model, profile: &Profile) -> Result<Platform, LowerError> {
    let internal = |message: String| LowerError {
        problems: vec![Problem {
            element: model.name.clone(),
            message,
        }],
    };
    let json = |v: serde_json::Result<serde_json::Value>| v.map_err(|e| internal(e.to_string()));
    let out = qed_transform::run(
        &LOWERING,
        &[metamodels::qed(), metamodels::profile()],
        metamodels::psm(),
        &[
            json(serde_json::to_value(model))?,
            json(serde_json::to_value(profile.to_model()))?,
        ],
    )
    .map_err(|refusals| LowerError {
        problems: refusals
            .lines()
            .map(|l| match l.split_once(": ") {
                Some((element, message)) => Problem {
                    element: element.to_string(),
                    message: message.to_string(),
                },
                None => Problem {
                    element: model.name.clone(),
                    message: l.to_string(),
                },
            })
            .collect(),
    })?;
    serde_json::from_value(out).map_err(|e| internal(e.to_string()))
}
