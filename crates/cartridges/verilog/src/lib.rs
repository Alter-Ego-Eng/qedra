//! The `verilog` cartridge: synthesisable SystemVerilog (IEEE 1800-2017,
//! synthesisable subset) from the domain model alone, for FPGAs and ASICs.
//!
//! - A package `<model>_pkg` holds the enumerations: the model's own, the
//!   states and events of each class, and the status of an event.
//! - Each class becomes a module: one register per attribute, with the width
//!   its range needs (signed when it can be negative), one state register,
//!   and a status register.
//! - One event per clock cycle, chosen by the `ev` input; each parameter is
//!   a signed 32-bit input, checked against its range.
//! - The next values are computed in 32-bit signed arithmetic, which the gate
//!   proves cannot overflow (rule `R.Overflow`), and truncated to the
//!   register width, which the gate proves lossless (rule `R.EffectRange`).
//! - An event is transactional: if the result would break a range or a rule,
//!   the registers keep their values and the status says so.
//! - Ranges and rules are also SystemVerilog assertions (outside synthesis),
//!   so simulation and formal tools check them on the real design.
//! - Each branch carries the id of the transition it implements.
//!
//! The files are made by the transformation
//! `model/transformations/verilog.tuml` and printed by the printing grammar
//! `model/grammar/system-verilog.print.ebnf` (step 54d); this crate gives it
//! the views of the model and checks that no name is used twice.

use qed_model::ir::Sensitivity;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use qed_cartridge_api::bounded::{self, BoundedClass, BoundedQuery, unsupported};
use qed_cartridge_api::procedure::{self, Procedures};
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::Model;
use qed_model::metamodels;
use qed_model::transformation::Transformation;
use serde_json::Value;

pub struct Verilog;

impl Cartridge for Verilog {
    fn id(&self) -> &'static str {
        "verilog"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["hardware"]
    }
    // The circuit writes no log and no message: an event gives a status.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        let target = targets::systemverilog();
        let classes = bounded::classes(model, target)?;
        let queries = bounded::queries(model, target)?;
        let procedures = procedure::procedures(model, target)?;
        check_names(model, &classes, &queries)?;
        let design = made(model, &procedures)?;
        for unit in design["units"].as_array().into_iter().flatten() {
            // A unit is written with its class around its attributes.
            let name = unit.as_object().and_then(|o| o.values().next());
            let name = name.and_then(|o| o["name"].as_str());
            let name = name.ok_or_else(|| fail("a file without a name"))?;
            out.emit(format!("{name}.sv"), print(unit)?)?;
        }
        Ok(())
    }
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("verilog: {e}"))
}

/// What the transformation `model/transformations/verilog.tuml` makes: the
/// package, then the module of each class. The engine checks it against
/// the metamodel of SystemVerilog. The procedures are already rewritten for
/// the target: the model's own, or, for the deliberate faults of step 62b,
/// procedures with a mistake.
pub fn made(model: &Model, procedures: &Procedures) -> Result<Value, CartridgeError> {
    static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
        qed_model::tuml::transformation::parse(include_str!(
            "../../../../model/transformations/verilog.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/verilog.tuml: {e}"))
    });
    let target = targets::systemverilog();
    qed_transform::run(
        &TRANSFORMATION,
        &[
            metamodels::bounded(),
            metamodels::procedure(),
            metamodels::qed(),
            metamodels::target(),
        ],
        metamodels::system_verilog(),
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

/// A file as text, by the printing grammar.
pub fn print(unit: &Value) -> Result<String, CartridgeError> {
    static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
        parse_ebnf(
            "system-verilog.print",
            include_str!("../../../../model/grammar/system-verilog.print.ebnf"),
        )
        .unwrap_or_else(|e| panic!("model/grammar/system-verilog.print.ebnf: {e}"))
    });
    qed_model::grammar::unparse::print(&GRAMMAR, "unit", unit).map_err(fail)
}

/// Names every generated module declares itself: model names must not take
/// them. The words of the language are in `model/targets/systemverilog.tuml`.
const PORTS: &[&str] = &["clk", "rst", "ev", "status", "accepted", "rules_ok"];

/// A name as an identifier, escaped like a reserved word of
/// `model/targets/systemverilog.tuml` if it is one, or one of `PORTS`.
fn ident(name: &str) -> String {
    let target = targets::systemverilog();
    if PORTS.contains(&name) {
        format!("{name}{}", target.escape_suffix.as_deref().unwrap_or("_"))
    } else {
        targets::escape(target, name)
    }
}

fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// Names already taken, in a package or in a module.
#[derive(Default)]
struct Names(BTreeSet<String>);

impl Names {
    fn add(&mut self, name: String, element: &str) -> Result<(), CartridgeError> {
        if self.0.contains(&name) {
            return Err(unsupported(
                element,
                format!(
                    "the generated SystemVerilog name `{name}` is used twice; rename an element"
                ),
            ));
        }
        self.0.insert(name);
        Ok(())
    }
}

/// Every name is generated once: package items, modules, and the ports and
/// signals of each module. The transformation names them from the model
/// without checking.
fn check_names(
    model: &Model,
    classes: &[BoundedClass<'_>],
    queries: &[BoundedQuery<'_>],
) -> Result<(), CartridgeError> {
    let mut package = Names::default();
    let prefix = snake(&model.name);
    package.add(format!("{prefix}_pkg"), &model.name)?;
    package.add(format!("{prefix}_status_t"), &model.name)?;
    for st in &targets::systemverilog().statuses {
        package.add(format!("{}_{}", upper(&model.name), st.name), &model.name)?;
    }
    for e in &model.enums {
        package.add(format!("{}_t", snake(&e.name)), &e.id)?;
        for l in &e.literals {
            package.add(format!("{}_{}", upper(&e.name), upper(&l.name)), &l.id)?;
        }
    }
    for b in classes {
        let class = snake(&b.class.name);
        package.add(class.clone(), &b.class.id)?;
        if let Some(m) = b.machine {
            package.add(format!("{class}_{}_t", snake(&m.name)), &m.id)?;
            for st in &m.states {
                let state = [&b.class.name, &m.name, &st.name].map(|n| upper(n));
                package.add(state.join("_"), &st.id)?;
            }
            package.add(format!("{class}_event_t"), &m.id)?;
            let event = |name: &str| format!("{}_EV_{name}", upper(&b.class.name));
            package.add(event("NONE"), &m.id)?;
            for e in &b.events {
                package.add(event(&upper(&e.name)), &e.transitions[0].id)?;
            }
        }
        check_module(b, queries)?;
    }
    Ok(())
}

/// The names inside the module of a class.
fn check_module(b: &BoundedClass<'_>, queries: &[BoundedQuery<'_>]) -> Result<(), CartridgeError> {
    let mut module = Names::default();
    let mut register = |name: String, element: &str| {
        module.add(format!("{name}_d"), element)?;
        module.add(format!("f_next_{name}"), element)?;
        module.add(name, element)
    };
    for v in &b.values {
        let name = ident(&snake(&v.attr.name));
        match v.capacity {
            None => register(name, &v.attr.id)?,
            // A list: its count, and a register for each position.
            Some(n) => {
                register(format!("{name}_count"), &v.attr.id)?;
                for position in 0..n {
                    register(format!("{name}_{position}"), &v.attr.id)?;
                }
            }
        }
    }
    if let Some(m) = b.machine {
        register(ident(&snake(&m.name)), &b.class.id)?;
    }
    let port = |of: &str, name: &str| ident(&format!("{}_{}", snake(of), snake(name)));
    for e in &b.events {
        for p in e.params {
            module.add(port(&e.name, &p.name), &e.transitions[0].id)?;
        }
    }
    for q in queries.iter().filter(|q| q.class == b.class.id) {
        let name = ident(&snake(&q.query.name));
        module.add(format!("{name}_out_of_range"), &q.query.id)?;
        module.add(name, &q.query.id)?;
        for p in &q.query.params {
            module.add(port(&q.query.name, &p.name), &q.query.id)?;
        }
    }
    Ok(())
}
