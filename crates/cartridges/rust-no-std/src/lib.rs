//! The `rust-no-std` cartridge: a `#![no_std]` Rust crate from the domain
//! model, for microcontrollers and as the core of WebAssembly components.
//!
//! - No heap, no `unsafe` (`#![forbid(unsafe_code)]`), no panics: every event
//!   returns `Result<(), Refusal>`.
//! - Fixed-width integer types chosen from the ranges; fields are private, so
//!   the ranges and rules can only change through events.
//! - Calculations in `i32`, which the gate proves cannot overflow
//!   (`R.Overflow`); results converted back with `TryFrom`, which the gate
//!   proves cannot fail (`R.EffectRange`): a failure would be refused as a
//!   broken rule, never a panic.
//! - An event works on a copy: effects read the values from before the
//!   event, the rules are checked on the copy, and the object changes only
//!   if they hold.
//! - Each branch carries the id of the transition it implements.
//! - A list (`list of at most N`) is a `List<T, N>`: an array and a length,
//!   with no heap; the gate proves that adding never exceeds the maximum
//!   (`R.ListFull`).
//!
//! The output is rustfmt- and clippy-clean.
//!
//! `src/lib.rs` is made by the transformation
//! `model/transformations/rust-no-std.tuml`, from the bounded view, the
//! procedures, the model and the Rust target (`model/targets/rust.tuml`),
//! and printed by the printing grammar `model/grammar/rust.print.ebnf`
//! (steps 54d and 56c). This crate checks what the transformation takes for
//! granted (the model's names give distinct Rust names), runs it, and writes
//! `Cargo.toml`.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use qed_cartridge_api::bounded::{self, BoundedClass, Kind, Range, unsupported};
use qed_cartridge_api::procedure;
use qed_cartridge_api::rust::{ident, pascal, snake};
use qed_cartridge_api::targets::{self, Outcome, Status, StorageType};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::{Model, Sensitivity};
use qed_model::metamodels;
use qed_model::target::ValueKind;
use qed_model::transformation::Transformation;
use serde_json::Value;

pub struct RustNoStd;

impl Cartridge for RustNoStd {
    fn id(&self) -> &'static str {
        "rust-no-std"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["embedded", "wasm"]
    }
    /// The crate writes no log or message; an object with personal data
    /// prints as its type alone.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let core = Core::new(input.model)?;
        let procedures = procedure::procedures(input.model, targets::rust())?;
        out.emit("Cargo.toml", core.cargo_toml())?;
        out.emit(".gitignore", "/target\n/Cargo.lock\n")?;
        out.emit("src/lib.rs", print(&file(input.model, &procedures)?)?)?;
        Ok(())
    }
}

/// The crate name of a model's core: `pump-model` (`pump_model` in code).
pub fn crate_name(model: &Model) -> String {
    format!("{}-model", snake(&model.name).replace('_', "-"))
}

/// The type that stores a range: the first type of `model/targets/rust.tuml`
/// that holds it. The bounded view keeps ranges within 32 bits, and the
/// target gate proves there is then always one (`choose_total`).
pub fn storage(r: &Range) -> &'static StorageType {
    targets::choose(targets::rust(), r).expect("the Rust target holds every 32-bit range")
}

/// The name of the type that stores a range (`u8`, `i16`, ...).
pub fn int_type(r: &Range) -> &'static str {
    &storage(r).name
}

/// The Rust type of a kind.
pub fn rust_type(model: &Model, k: &Kind) -> String {
    match k {
        Kind::IntKind { range: r } => int_type(r).to_string(),
        Kind::BoolKind => qed_cartridge_api::rust::value_type(ValueKind::TruthValues),
        Kind::EnumKind { enumeration: e } => pascal(
            model
                .enums
                .iter()
                .find(|x| x.id == *e)
                .map_or(e.as_str(), |x| x.name.as_str()),
        ),
    }
}

/// The name of the enumeration of a class's states, if it has a state
/// machine.
pub fn state_type(c: &BoundedClass<'_>) -> Option<String> {
    c.machine
        .map(|m| format!("{}{}", pascal(&c.class.name), pascal(&m.name)))
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("rust-no-std: {e}"))
}

/// The crate's source, as an instance of the metamodel of Rust, from
/// procedures already rewritten for the Rust target.
pub fn file(model: &Model, procedures: &procedure::Procedures) -> Result<Value, CartridgeError> {
    static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
        qed_transform::shipped(include_str!(
            "../../../../model/transformations/rust-no-std.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/rust-no-std.tuml: {e}"))
    });
    let target = targets::rust();
    qed_transform::run(
        &TRANSFORMATION,
        &[
            metamodels::bounded(),
            metamodels::procedure(),
            metamodels::qed(),
            metamodels::target(),
        ],
        metamodels::rust(),
        &[
            serde_json::to_value(bounded::view(model, target)?).map_err(fail)?,
            serde_json::to_value(procedures).map_err(fail)?,
            serde_json::to_value(model).map_err(fail)?,
            serde_json::to_value(target).map_err(fail)?,
        ],
    )
    // A refusal says its element first, one a line.
    .map_err(CartridgeError::Transformation)
}

/// A source file as text, by the printing grammar.
pub fn print(file: &Value) -> Result<String, CartridgeError> {
    static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
        parse_ebnf(
            "rust.print",
            include_str!("../../../../model/grammar/rust.print.ebnf"),
        )
        .unwrap_or_else(|e| panic!("model/grammar/rust.print.ebnf: {e}"))
    });
    qed_model::grammar::unparse::print(&GRAMMAR, "source_file", file).map_err(fail)
}

/// The core crate of a model: its classes as Rust stores them, and the
/// names it gives them.
pub struct Core<'a> {
    model: &'a Model,
    classes: Vec<BoundedClass<'a>>,
    /// The operations the model calls: the methods of `Library`.
    bridges: Vec<bounded::Bridge<'a>>,
}

impl<'a> Core<'a> {
    pub fn new(model: &'a Model) -> Result<Core<'a>, CartridgeError> {
        let target = targets::rust();
        let core = Core {
            model,
            classes: bounded::classes(model, target)?,
            bridges: bounded::bridges(model, target)?,
        };
        bounded::queries(model, target)?;
        core.check_unique()?;
        Ok(core)
    }

    pub fn classes(&self) -> &[BoundedClass<'a>] {
        &self.classes
    }

    /// Every type and every method is generated once: the transformation
    /// names them from the model without checking.
    fn check_unique(&self) -> Result<(), CartridgeError> {
        let mut types = BTreeSet::from(["Refusal".to_string()]);
        let mut add = |name: String, element: &str| {
            if types.insert(name.clone()) {
                Ok(())
            } else {
                Err(unsupported(
                    element,
                    format!(
                        "the generated Rust type `{name}` is declared twice; rename an element"
                    ),
                ))
            }
        };
        for e in &self.model.enums {
            add(pascal(&e.name), &e.id)?;
        }
        if let Some(b) = self.bridges.iter().find(|b| b.op.cases.is_empty()) {
            add("Library".to_string(), &b.op.id)?;
        }
        for c in &self.classes {
            add(pascal(&c.class.name), &c.class.id)?;
            if let Some(t) = state_type(c) {
                add(t, &c.class.id)?;
            }
            // Methods: getters, events and the generated ones.
            let mut methods = BTreeSet::from(["new", "rules_hold", "commit"].map(String::from));
            let mut method = |name: String, element: &str| {
                if methods.insert(name.clone()) {
                    Ok(())
                } else {
                    Err(unsupported(
                        element,
                        format!(
                            "the generated method `{name}` is declared twice; rename an element"
                        ),
                    ))
                }
            };
            for v in &c.values {
                method(ident(&snake(&v.attr.name)), &v.attr.id)?;
            }
            if let Some(m) = c.machine {
                method(ident(&snake(&m.name)), &m.id)?;
            }
            for e in &c.events {
                method(ident(&snake(&e.name)), &e.transitions[0].id)?;
            }
        }
        Ok(())
    }

    pub fn cargo_toml(&self) -> String {
        format!(
            "# @generated by qed cartridge `rust-no-std` from the model `{}`, version {}.\n\
             # Do not edit: change the model, then run `qed gen`.\n\
             [package]\n\
             name = \"{}\"\n\
             version = \"{}.0.0\"\n\
             edition = \"2024\"\n\
             publish = false\n\
             \n\
             # A project of its own, outside any enclosing workspace.\n\
             [workspace]\n",
            self.model.name,
            self.model.version,
            crate_name(self.model),
            self.model.version
        )
    }
}

/// The outcomes an event can be refused with, in the order of the target.
pub fn refusals() -> Vec<&'static Status> {
    targets::rust()
        .statuses
        .iter()
        .filter(|s| !matches!(s.meaning, Outcome::Ok | Outcome::InvalidArgument))
        .collect()
}
