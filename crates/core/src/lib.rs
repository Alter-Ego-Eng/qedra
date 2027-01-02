//! qed as a library: what the commands do, on texts and models held in
//! memory (roadmap step 60).
//!
//! The modules hold the work of the commands: plain functions that take a
//! [`Workspace`] of named texts and [`Tools`] (the gate, the lexicon), and
//! print nothing, end nothing and keep nothing. The `qed` command is a
//! client of them. They run on the caller's thread and may panic, as any
//! code with a fault.
//!
//! A [`Library`] is the same work for a program that takes models from
//! outside, and the interface every binding offers: its operations, results
//! and failures are the model `model/self/library.tuml`. A panic becomes a
//! failure, texts are limited in size and depth, and a call takes no longer
//! than its time limit. See `docs/guide/library.md`.

pub mod applying;
pub mod asking;
pub mod checking;
pub mod comparing;
pub mod conflicts;
pub mod contract;
#[cfg(feature = "records")]
pub mod data;
pub mod evaluating;
pub mod found;
pub mod gate;
mod gatefix;
pub mod generating;
pub mod inquiring;
pub mod library;
pub mod limits;
pub mod merging;
mod nested;
pub mod outside;
pub mod owning;
pub mod planning;
pub mod preferences;
pub mod reading;
pub mod report;
pub mod several;
pub mod sha256;
pub mod transformations;
mod unbounded;
mod workspace;

use std::fmt;

use serde_json::{Value, json};

pub use found::{Asked, Found, Unread};
pub use gate::{Gate, ProcessGate, Question, Tools};
pub use library::{Library, Operations};
pub use qed_mda::Profile;
pub use qed_model::clock::Limit;
pub use workspace::{Workspace, name_of};

pub type Result<T> = std::result::Result<T, Error>;

/// Why a command gave no result.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The texts cannot be used: whoever wrote them has something to fix.
    Refused {
        /// What the command says.
        message: String,
        /// The same as problems of the contract.
        problems: Vec<Value>,
    },
    /// The caller asked for what is not there: a text, a profile, a
    /// cartridge.
    Misuse(String),
    /// The gate cannot be run, or is not of this version.
    Gate(String),
    /// The caller's time limit was over.
    TimeLimit,
    /// A fault of qed.
    Fault(String),
}

impl Error {
    /// A text that cannot be read, with no one place to point at.
    pub fn unread(message: impl ToString) -> Error {
        let message = message.to_string();
        Error::Refused {
            problems: contract::normalised(json!([{"rule": "Read", "message": message}])),
            message,
        }
    }

    /// A text that cannot be read, called `file`, at the place of `e`.
    pub(crate) fn unread_at(file: &str, e: &qed_model::tuml::Error) -> Error {
        Error::unread_all(file, std::slice::from_ref(e))
    }

    /// A text that cannot be read, called `file`, for every one of `errors`.
    pub(crate) fn unread_all(file: &str, errors: &[qed_model::tuml::Error]) -> Error {
        let problem = |e: &qed_model::tuml::Error| {
            json!({
                "rule": "Read",
                "message": e.message,
                "location": {"file": file, "line": e.pos.line, "column": e.pos.column},
            })
        };
        let lines: Vec<String> = errors.iter().map(|e| format!("{file}: {e}")).collect();
        Error::Refused {
            problems: contract::normalised(errors.iter().map(problem).collect()),
            message: lines.join("\n"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Refused { message, .. }
            | Error::Misuse(message)
            | Error::Gate(message)
            | Error::Fault(message) => f.write_str(message),
            Error::TimeLimit => f.write_str("the time limit is over"),
        }
    }
}

impl std::error::Error for Error {}

#[doc = include_str!("../../../docs/guide/library.md")]
#[cfg(doctest)]
pub struct Guide;
