//! The `c-embedded` cartridge: C11 for embedded targets, from the domain model
//! alone (no platform model: no database, no network, no heap).
//!
//! The header and the source are made by the transformation
//! `model/transformations/c-embedded.tuml`, from the bounded view, the
//! procedures, the model and the C target (`model/targets/c.tuml`), and
//! printed by the printing grammar `model/grammar/c.print.ebnf` (step 54d).
//! This crate checks what the transformation takes for granted (the model's
//! names give distinct C names) and runs it.
//!
//! Written with MISRA C:2012 in mind:
//! - fixed-width integer types, chosen from the ranges of the model;
//! - every calculation in `int32_t`, which the gate proves cannot overflow
//!   (rule `R.Overflow`), and explicit casts back to the storage type, which
//!   the gate proves lossless (rule `R.EffectRange`);
//! - no dynamic memory, no recursion, no library calls;
//! - a single exit point per function and a final `else` on every chain;
//! - every operation fully parenthesised;
//! - every branch commented with the id of the model element it implements,
//!   for traceability.
//!
//! An event runs on a copy of the object (`next`): its effects read the values
//! from before the event, the rules are checked on the copy, and the object
//! changes only if they hold (transactional).
//!
//! A list (`list of at most N`) is an array of N elements and a count. Sums
//! and quantifiers (`there is`, `for each`) are static functions with one
//! bounded loop each; adding checks the room the gate proved (`R.ListFull`)
//! before writing, so no write can leave the array.
//!
//! The code carries ACSL contracts, for Frama-C's WP to prove on the C
//! itself, independently of the gate (`scripts/check-frama-c.sh`):
//! - a predicate `PREFIX_valid` per class: the ranges and the rules that are
//!   plain arithmetic (a rule that calls a sum or a quantifier is left out,
//!   and said so);
//! - `PREFIX_rules_hold` returns true only for a valid object, and for every
//!   valid one when the predicate states every rule;
//! - every event keeps a valid object valid, leaves it unchanged when it
//!   does not succeed and, when the predicate states every rule and no
//!   integrator's function is called, never fails its own rule check: the
//!   gate's proof, done again on the generated C;
//! - loop invariants, assigns clauses and variants for every loop, so with
//!   `-wp-rte` no overflow, no out-of-bounds access and no unsigned wrap is
//!   left unproved.

use qed_model::ir::Sensitivity;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use qed_cartridge_api::bounded::{self, unsupported};
use qed_cartridge_api::procedure::{self, Value};
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::Model;
use qed_model::transformation::Transformation;

pub struct CEmbedded;

impl Cartridge for CEmbedded {
    fn id(&self) -> &'static str {
        "c-embedded"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["embedded"]
    }
    // The code writes no log and no message: an event returns a status.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        let target = targets::c();
        let classes = bounded::classes(model, target)?;
        let bridges = bounded::bridges(model, target)?;
        bounded::queries(model, target)?;
        let procedures = procedure::procedures(model, target)?;
        check_names(model, &classes, &bridges)?;
        check_library(model, &bridges, &procedures)?;
        let prefix = snake(&model.name);
        out.emit(
            format!("{prefix}.h"),
            print(&file(model, &procedures, None)?)?,
        )?;
        out.emit(
            format!("{prefix}.c"),
            print(&file(model, &procedures, Some("source"))?)?,
        )?;
        Ok(())
    }
}

/// The header, or, asked for `source`, the source of a model, as an
/// instance of the metamodel of C, from procedures already rewritten for
/// the C target: the model's own, or, for the deliberate faults of step
/// 62b, procedures with a mistake.
pub fn file(
    model: &Model,
    procedures: &procedure::Procedures,
    entry: Option<&str>,
) -> Result<serde_json::Value, CartridgeError> {
    made(entry, &inputs(model, procedures)?)
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("c-embedded: {e}"))
}

/// The inputs of the transformation: the bounded view, the procedures,
/// the model and the C target, each as JSON.
fn inputs(
    model: &Model,
    procedures: &procedure::Procedures,
) -> Result<[serde_json::Value; 4], CartridgeError> {
    let target = targets::c();
    let json = |v: serde_json::Result<serde_json::Value>| v.map_err(fail);
    Ok([
        json(serde_json::to_value(bounded::view(model, target)?))?,
        json(serde_json::to_value(procedures))?,
        json(serde_json::to_value(model))?,
        json(serde_json::to_value(target))?,
    ])
}

/// The file the transformation `model/transformations/c-embedded.tuml`
/// makes from its entry labelled `entry` (`source`), or from its first (the
/// header).
fn made(
    entry: Option<&str>,
    inputs: &[serde_json::Value],
) -> Result<serde_json::Value, CartridgeError> {
    static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
        qed_model::tuml::transformation::parse(include_str!(
            "../../../../model/transformations/c-embedded.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/c-embedded.tuml: {e}"))
    });
    use qed_model::metamodels;
    qed_transform::run_entry(
        &TRANSFORMATION,
        entry,
        &[
            metamodels::bounded(),
            metamodels::procedure(),
            metamodels::qed(),
            metamodels::target(),
        ],
        metamodels::c(),
        inputs,
    )
    .map_err(fail)
}

/// A file as text, by the printing grammar `model/grammar/c.print.ebnf`: as
/// the engine made it, which checked it against the metamodel of C.
pub fn print(file: &serde_json::Value) -> Result<String, CartridgeError> {
    static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
        parse_ebnf(
            "c.print",
            include_str!("../../../../model/grammar/c.print.ebnf"),
        )
        .unwrap_or_else(|e| panic!("model/grammar/c.print.ebnf: {e}"))
    });
    qed_model::grammar::unparse::print(&GRAMMAR, "file", file).map_err(fail)
}

/// `ITEM_COUNT`.
fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// Every global identifier is generated once, and no attribute takes the
/// name of its class's state machine: the transformation names them from
/// the model without checking.
fn check_names(
    model: &Model,
    classes: &[bounded::BoundedClass<'_>],
    bridges: &[bounded::Bridge<'_>],
) -> Result<(), CartridgeError> {
    let target = targets::c();
    for b in classes {
        if let Some(m) = b.machine {
            let state = targets::escape(target, &snake(&m.name));
            if b.values
                .iter()
                .any(|v| targets::escape(target, &snake(&v.attr.name)) == state)
            {
                return Err(unsupported(
                    &b.class.id,
                    "an attribute has the name of the state machine",
                ));
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut add = |name: String, element: &str| {
        if seen.insert(name.clone()) {
            Ok(())
        } else {
            Err(unsupported(
                element,
                format!("the generated C name `{name}` is used twice; rename an element"),
            ))
        }
    };
    let prefix = snake(&model.name);
    let enum_type = |id: &str| {
        let e = model.enums.iter().find(|e| e.id == id);
        format!("{}_t", snake(e.map_or(id, |e| e.name.as_str())))
    };
    add(format!("{prefix}_status_t"), &model.name)?;
    for s in &target.statuses {
        add(
            format!("{}_{}", prefix.to_ascii_uppercase(), s.name),
            &model.name,
        )?;
    }
    for e in &model.enums {
        add(enum_type(&e.id), &e.id)?;
        for l in &e.literals {
            add(format!("{}_{}", upper(&e.name), upper(&l.name)), &l.id)?;
        }
    }
    for b in bridges {
        let name = targets::escape(target, &snake(&b.op.name));
        add(format!("{prefix}_{name}"), &b.op.id)?;
    }
    for b in classes {
        let c = b.class;
        let class = snake(&c.name);
        add(format!("{class}_t"), &c.id)?;
        add(format!("{class}_init"), &c.id)?;
        add(format!("{class}_rules_hold"), &c.id)?;
        if let Some(m) = b.machine {
            add(format!("{class}_{}_t", snake(&m.name)), &m.id)?;
            for st in &m.states {
                add(
                    format!(
                        "{}_{}_{}",
                        class.to_ascii_uppercase(),
                        upper(&m.name),
                        upper(&st.name)
                    ),
                    &st.id,
                )?;
            }
            for e in &b.events {
                add(format!("{class}_{}", snake(&e.name)), &e.transitions[0].id)?;
            }
        }
    }
    Ok(())
}

/// The library functions the transformation writes: those of operations
/// defined by cases over integers, truths and enumerations. The language
/// does not let a case read a list parameter yet; an operation that would
/// is refused rather than left without its function.
fn check_library(
    model: &Model,
    bridges: &[bounded::Bridge<'_>],
    procedures: &procedure::Procedures,
) -> Result<(), CartridgeError> {
    for b in bridges
        .iter()
        .filter(|b| !b.op.cases.is_empty() && bounded::is_called(model, &b.op.id))
    {
        let scalar = b.op.params.iter().all(|p| p.capacity.is_none())
            && procedures
                .computations
                .iter()
                .filter(|c| c.operation == b.op.id)
                .flat_map(|c| &c.cases)
                .flat_map(|a| a.condition.iter().chain(a.result.iter()))
                .all(|v| !procedure::any(v, &|x| !scalar(x)));
        if !scalar {
            return Err(unsupported(
                &b.op.id,
                "an operation defined by cases that reads a list or a stored value is not written for C targets yet",
            ));
        }
    }
    Ok(())
}

/// A value of integers, truths and enumerations, compared, combined and
/// chosen.
fn scalar(x: &Value) -> bool {
    matches!(
        x,
        Value::Truth { .. }
            | Value::Constant { .. }
            | Value::Literal { .. }
            | Value::Name { .. }
            | Value::Unary { .. }
            | Value::Binary { .. }
            | Value::Choice { .. }
    )
}
