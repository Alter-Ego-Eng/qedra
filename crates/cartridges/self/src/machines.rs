//! State machines of a self model (step 27): qed's own processes, such as
//! the change loop (`model/self/process.tuml`). A machine is lowered to an
//! enumeration of its states and an attribute of its class that holds the
//! current one, so the structure, its JSON and its Lean twin come from the
//! code that generates every other class; each event then becomes a method
//! in Rust and a function in Lean that fire the first transition whose state
//! and condition hold, with the effects computed from the values before it.

use qed_model::ir::{Expr, StateMachine, Transition};

use std::sync::LazyLock;

use qed_model::metamodels;
use qed_model::transformation::Transformation;
use qed_model::tuml;

use super::*;
use crate::rust_rules::bare;

/// The attribute that holds the current state of a machine, as the
/// transformation names it: its name in camel case (`progress` for
/// `Progress`).
fn state_attr(sm: &StateMachine) -> String {
    qed_model::naming::camel(&sm.name)
}

static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!("../../../../model/transformations/self.tuml"))
        .unwrap_or_else(|e| panic!("model/transformations/self.tuml: {e}"))
});

/// The model with each machine as an enumeration of its states and an
/// attribute of its class, initially its initial state: the transformation
/// `model/transformations/self.tuml`, written in qed.
pub(super) fn lower(model: &Model) -> Result<Model, CartridgeError> {
    let input =
        serde_json::to_value(model).map_err(|e| CartridgeError::Transformation(e.to_string()))?;
    let qed = metamodels::qed();
    let out = qed_transform::run(&TRANSFORMATION, &[qed], qed, &[input])
        .map_err(CartridgeError::Transformation)?;
    serde_json::from_value(out).map_err(|e| CartridgeError::Transformation(e.to_string()))
}

impl<'m> Meta<'m> {
    /// The machines of the model, each with its class.
    fn machines(&self) -> Vec<(&'m Class, &'m StateMachine)> {
        self.model
            .classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref().map(|sm| (c, sm)))
            .collect()
    }

    /// The events of a machine in the order they are first written, each
    /// with its transitions in the order written.
    fn events(sm: &'m StateMachine) -> Result<Vec<(&'m str, Vec<&'m Transition>)>, CartridgeError> {
        let mut out: Vec<(&str, Vec<&Transition>)> = Vec::new();
        for t in &sm.transitions {
            // Lists, calls and times in a process are refused by
            // `model/transformations/self.tuml`.
            match out.iter_mut().find(|(e, _)| *e == t.event.name) {
                // One method per event: its transitions take the same
                // parameters.
                Some((_, ts)) if ts[0].event.params != t.event.params => {
                    return Err(unsupported(
                        &t.id,
                        "transitions of one event with different parameters in a process",
                    ));
                }
                Some((_, ts)) => ts.push(t),
                None => out.push((&t.event.name, vec![t])),
            }
        }
        Ok(out)
    }

    /// The name of a state, from its id.
    fn state_name(sm: &StateMachine, id: &str) -> String {
        sm.states
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| last(id), |s| s.name.clone())
    }

    /// The initial values of a class's attributes, each as a term.
    fn initials(
        &self,
        c: &'m Class,
        term: impl Fn(&Expr) -> Result<String, CartridgeError>,
    ) -> Result<Vec<(String, String)>, CartridgeError> {
        c.attrs
            .iter()
            .map(|a| {
                let v = a.initial.as_ref().ok_or_else(|| {
                    unsupported(&a.id, "an attribute of a process without an initial value")
                })?;
                Ok((a.name.clone(), term(v)?))
            })
            .collect()
    }

    /// Each machine as Rust: a constructor with the initial values, and a
    /// method per event that fires its first transition whose state and
    /// condition hold and says whether one did.
    pub(super) fn rust_machines(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for (c, sm) in self.machines() {
            let field = rust_ident(&snake(&state_attr(sm)));
            s.push_str(&format!("\n#[rustfmt::skip]\nimpl {} {{\n", c.name));
            s.push_str(&format!(
                "    /// A {} as it starts: every attribute at its initial value, in state {}.\n    pub fn initial() -> Self {{\n        Self {{\n",
                c.name,
                Self::state_name(sm, &sm.initial)
            ));
            for (n, v) in self.initials(c, |e| self.rust_term(c, e, &sm.id).map(bare))? {
                s.push_str(&format!("            {}: {v},\n", rust_ident(&snake(&n))));
            }
            s.push_str("        }\n    }\n");
            for (event, ts) in Self::events(sm)? {
                let mut body = String::new();
                for t in &ts {
                    let mut cond = format!(
                        "self.{field} == {}::{}",
                        sm.name,
                        Self::state_name(sm, &t.source)
                    );
                    if let Some(g) = &t.guard {
                        cond.push_str(&format!(" && {}", self.rust_term(c, g, &t.id)?));
                    }
                    body.push_str(&format!("        if {cond} {{\n"));
                    // Every new value from the values before the transition.
                    let mut sets = Vec::new();
                    for (i, a) in t.effect.iter().enumerate() {
                        let attr = self.member_attr(&a.target, &t.id)?;
                        body.push_str(&format!(
                            "            let value{i} = {};\n",
                            bare(self.rust_term(c, &a.value, &t.id)?)
                        ));
                        sets.push(format!(
                            "            self.{} = value{i};\n",
                            rust_ident(&snake(&attr.name))
                        ));
                    }
                    body.push_str(&sets.concat());
                    body.push_str(&format!(
                        "            self.{field} = {}::{};\n            return true;\n        }}\n",
                        sm.name,
                        Self::state_name(sm, &t.target)
                    ));
                }
                // The event's parameters; a value outside its range fires
                // nothing, as a service refuses it.
                let params = &ts[0].event.params;
                let (args, prologue, outside) = self.rust_params(params, &body, &sm.id)?;
                let mut sig = vec!["&mut self".to_string()];
                sig.extend(args);
                s.push_str(&format!(
                    "\n    /// Event \"{}\": fires the first transition whose state and condition hold; whether one did.\n    pub fn {}({}) -> bool {{\n{prologue}",
                    qed_model::tuml::names::words(event),
                    rust_ident(&snake(event)),
                    sig.join(", ")
                ));
                if let Some(c) = outside {
                    s.push_str(&format!(
                        "        if {c} {{\n            return false;\n        }}\n"
                    ));
                }
                s.push_str(&body);
                s.push_str("        false\n    }\n");
            }
            s.push_str("}\n");
        }
        Ok(s)
    }

    /// Each machine as Lean: the object as it starts, and a function per
    /// event giving the object after its first transition whose state and
    /// condition hold, or none.
    pub(super) fn lean_machines(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for (c, sm) in self.machines() {
            if s.is_empty() {
                s.push_str("\n/-! ## State machines -/\n");
            }
            let field = lean_ident(&state_attr(sm));
            let initials = self.initials(c, |e| self.lean_expr(c, e, &sm.id))?;
            let fields: Vec<String> = initials
                .iter()
                .map(|(n, v)| format!("{} := {v}", lean_ident(n)))
                .collect();
            s.push_str(&format!(
                "\n/-- A {} as it starts, in state {}. -/\ndef {}.initial : {} :=\n  {{ {} }}\n",
                c.name,
                Self::state_name(sm, &sm.initial),
                c.name,
                c.name,
                fields.join(", ")
            ));
            for (event, ts) in Self::events(sm)? {
                let (binders, inside) = self.lean_params(&ts[0].event.params, &sm.id)?;
                let decl: String = binders
                    .iter()
                    .map(|(b, t)| format!(" ({b} : {t})"))
                    .collect();
                s.push_str(&format!(
                    "\n/-- Event \"{}\": the {} after the first transition whose state and condition hold, or none. -/\ndef {}.{} (x : {}){decl} : Option {} :=\n",
                    qed_model::tuml::names::words(event),
                    c.name,
                    c.name,
                    lean_ident(event),
                    c.name,
                    c.name
                ));
                if let Some(c) = &inside {
                    s.push_str(&format!("  if ¬ ({c}) then none else\n"));
                }
                for t in ts {
                    let mut cond = format!(
                        "x.{field} = {}.{}",
                        sm.name,
                        lean_ident(&Self::state_name(sm, &t.source))
                    );
                    if let Some(g) = &t.guard {
                        cond.push_str(&format!(" ∧ {}", self.lean_expr(c, g, &t.id)?));
                    }
                    let mut sets = Vec::new();
                    for a in &t.effect {
                        let attr = self.member_attr(&a.target, &t.id)?;
                        sets.push(format!(
                            "{} := {}",
                            lean_ident(&attr.name),
                            self.lean_expr(c, &a.value, &t.id)?
                        ));
                    }
                    sets.push(format!(
                        "{field} := {}.{}",
                        sm.name,
                        lean_ident(&Self::state_name(sm, &t.target))
                    ));
                    s.push_str(&format!(
                        "  if {cond} then some {{ x with {} }} else\n",
                        sets.join(", ")
                    ));
                }
                s.push_str("  none\n");
            }
        }
        Ok(s)
    }
}

/// A machine of an abstract class is refused by the transformation, with
/// the reason.
#[test]
fn machines_of_abstract_classes_are_refused() {
    let text = "Model M, version 1.\n\nA Run is abstract and has:\n  - count: integer from 0 to 9, initially 0\n\nState machine Life for a Run:\n  - states: Idle (initial), Busy\n  - on start, Idle becomes Busy\n";
    let model = qed_model::tuml::parse(text).unwrap();
    match lower(&model) {
        Err(CartridgeError::Transformation(e)) => assert!(e.contains("abstract class"), "{e}"),
        other => panic!("{other:?}"),
    }
}

/// Each refusal of `model/transformations/self.tuml` fires on a model that
/// needs it, with its reason; a model the cartridge prints is not refused.
#[test]
fn what_the_cartridge_does_not_generate_is_refused_by_the_transformation() {
    let refused = |text: &str| -> String {
        let model = qed_model::tuml::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        match lower(&model) {
            Err(CartridgeError::Transformation(e)) => e,
            other => panic!("{other:?}\n{text}"),
        }
    };
    let m = "Model M, version 1.\n\n";
    let part = "A Part has:\n  - name: text\n  - stock: integer\n  - price: decimal\n\nA Bin has:\n  - parts: list of Part\n\n";
    for (text, reason) in [
        (
            format!(
                "{m}A Shape is abstract and has:\n  - name: text\n\nA Round is a kind of Shape and has:\n  - radius: integer\n\nA Small is a kind of Round and has:\n  - size: integer\n"
            ),
            "only concrete subclasses of an abstract class",
        ),
        (
            format!("{m}A Node has:\n  - next: Node\n"),
            "a concrete class that contains itself",
        ),
        (
            format!("{m}{part}Query all:\n  each Part.\n"),
            "no stored objects",
        ),
        (
            format!(
                "{m}{part}Query cheap for a Bin:\n  each part of the parts, ordered by the price.\n"
            ),
            "an ordering by a decimal",
        ),
        (
            format!(
                "{m}A Run has:\n  - count: integer from 0 to 9\n\nState machine Life for a Run:\n  - states: Idle (initial), Busy\n  - on start, Idle becomes Busy\n"
            ),
            "an attribute of a process without an initial value",
        ),
    ] {
        let e = refused(&text);
        assert!(e.contains(reason), "{e}\n{text}");
    }
}
