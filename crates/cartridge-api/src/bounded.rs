//! The bounded view of a model, shared by cartridges for fixed-size targets
//! (embedded C, `no_std` Rust, hardware, WebAssembly): every value has a fixed
//! width and an initial value, every integer a range within 32 bits, and there
//! is no heap, so no references, associations or class hierarchies.
//!
//! As with AndroMDA's metafacades, the shape of the view is generated: `View`
//! and its parts come from `model/self/bounded.tuml`. This module is the
//! hand-written logic: `view` computes it from a model, refusing what the
//! target model states it cannot store (`Refused:` in `model/targets/*.tuml`),
//! with the target's own reason and the element at fault, so every
//! fixed-size target refuses the same models for the reasons it states.
//! `classes` resolves the view's ids into borrowed wrappers for printers.

use qed_model::ir::{
    AttrKind, Attribute, Class, Expr, Model, Operation, Parameter, PrimType, Query, StateMachine,
    Transition, TypeRef,
};
use qed_model::target::{Construct, Target};
use qed_model::tuml::target::construct_words;

pub use qed_model::bounded::{
    BoundedClass as ClassView, BoundedOperation as OperationView, Event as EventView, Kind, Param,
    Range, Value as ValueView, View,
};

use crate::CartridgeError;

pub const INT32_MIN: i64 = -2_147_483_648;
pub const INT32_MAX: i64 = 2_147_483_647;

/// The range of an integer kind.
pub fn range(kind: &Kind) -> Option<&Range> {
    match kind {
        Kind::IntKind { range } => Some(range),
        _ => None,
    }
}

/// A stored attribute.
pub struct Value<'a> {
    pub attr: &'a Attribute,
    /// The kind of the value, or of each element of a list.
    pub kind: Kind,
    /// The initial value; absent for a list, which starts empty.
    pub initial: Option<&'a Expr>,
    /// The most elements of a list; absent for a single value.
    pub capacity: Option<i64>,
}

/// An event: every transition on it, with the parameters they share.
pub struct Event<'a> {
    pub name: String,
    pub params: &'a [Parameter],
    /// The kind of each parameter, in order.
    pub kinds: Vec<Kind>,
    pub transitions: Vec<&'a Transition>,
}

/// An operation the model calls, bound by the target to a library.
pub struct Bridge<'a> {
    pub op: &'a Operation,
    /// The kind of each parameter (of each element, for a list), in order.
    pub kinds: Vec<Kind>,
    pub result: Kind,
}

pub struct BoundedClass<'a> {
    pub class: &'a Class,
    pub values: Vec<Value<'a>>,
    pub machine: Option<&'a StateMachine>,
    pub events: Vec<Event<'a>>,
}

pub fn unsupported(element: &str, reason: impl Into<String>) -> CartridgeError {
    CartridgeError::Unsupported {
        element: element.to_string(),
        reason: reason.into(),
    }
}

/// The refusal of a construct, with the reason the target model states
/// (`what` + reason: "the count" + "needs a range ...").
fn refuse(target: &Target, construct: Construct, element: &str, what: &str) -> CartridgeError {
    let reason = target
        .refuses
        .iter()
        .find(|r| r.construct == construct)
        .map_or_else(
            || {
                format!(
                    "is {}, which {} targets cannot store",
                    construct_words(&construct),
                    target.name
                )
            },
            |r| r.reason.clone(),
        );
    unsupported(element, format!("{what} {reason}"))
}

/// An operation that calls itself (`decreasing the n`, step 35b): its calls
/// stay calls, which fixed-size procedures cannot hold; every fixed-size
/// target refuses it (the target gate requires it).
///
/// A value computed in rounds (step 35c) is refused by the targets whose
/// model says so (`Refused: a value computed in rounds`).
pub fn recursion(model: &Model, target: &Target) -> Result<(), CartridgeError> {
    if let Some(o) = model.operations.iter().find(|o| o.measure.is_some()) {
        return Err(refuse(
            target,
            Construct::Recursion,
            &o.id,
            &format!("the operation {}", words(&o.name)),
        ));
    }
    let refused = target
        .refuses
        .iter()
        .any(|r| r.construct == Construct::Rounds);
    if !refused {
        return Ok(());
    }
    // Each element as JSON text: a repeated value anywhere in it shows.
    let json = |x: Result<String, serde_json::Error>| x.unwrap_or_default();
    let mut elements: Vec<(&str, String)> = Vec::new();
    for c in &model.classes {
        elements.extend(
            c.invariants
                .iter()
                .map(|i| (i.id.as_str(), json(serde_json::to_string(i)))),
        );
        elements.extend(
            c.derived
                .iter()
                .map(|d| (d.id.as_str(), json(serde_json::to_string(d)))),
        );
        if let Some(m) = &c.statemachine {
            elements.extend(
                m.transitions
                    .iter()
                    .map(|t| (t.id.as_str(), json(serde_json::to_string(t)))),
            );
        }
    }
    elements.extend(
        model
            .operations
            .iter()
            .map(|o| (o.id.as_str(), json(serde_json::to_string(o)))),
    );
    elements.extend(
        model
            .queries
            .iter()
            .map(|q| (q.id.as_str(), json(serde_json::to_string(q)))),
    );
    match elements.iter().find(|(_, x)| x.contains("{\"Repeat\":")) {
        Some((id, _)) => Err(refuse(
            target,
            Construct::Rounds,
            id,
            "a value computed in rounds",
        )),
        None => Ok(()),
    }
}

/// The bounded view of a model for a target, or the first construct the
/// target cannot store.
pub fn view(model: &Model, target: &Target) -> Result<View, CartridgeError> {
    recursion(model, target)?;
    crate::procedure::refuse_made_texts(model)?;
    // An object that belongs to one of two owners is linked to it: its own
    // reason first.
    if let Some(c) = model.classes.iter().find(|c| !c.owners.is_empty()) {
        let owners: Vec<String> = c
            .owners
            .iter()
            .map(|o| format!("{} {o}", qed_model::naming::article(o, false)))
            .collect();
        return Err(refuse(
            target,
            Construct::Association,
            &c.id,
            &format!("the {}, which belongs to {},", c.name, owners.join(" or ")),
        ));
    }
    if let Some(a) = model.associations.first() {
        return Err(refuse(
            target,
            Construct::Association,
            &a.id,
            &format!("the association {}", a.name),
        ));
    }
    Ok(View {
        model: model.name.clone(),
        target: target.name.clone(),
        classes: model
            .classes
            .iter()
            .map(|c| class(c, target))
            .collect::<Result<_, _>>()?,
        operations: model
            .operations
            .iter()
            .map(|o| operation(o, target))
            .collect::<Result<_, _>>()?,
    })
}

fn operation(o: &Operation, target: &Target) -> Result<OperationView, CartridgeError> {
    let name = words(&o.name);
    if target
        .refuses
        .iter()
        .any(|r| r.construct == Construct::Bridge)
    {
        return Err(refuse(
            target,
            Construct::Bridge,
            &o.id,
            &format!("the operation {name}"),
        ));
    }
    let mut params = Vec::new();
    for p in &o.params {
        let what = format!("the parameter {} of {name}", words(&p.name));
        if p.fewest.is_some() {
            return Err(unsupported(
                &o.id,
                format!(
                    "{what} holds a minimum of values, which fixed-size targets do not check yet"
                ),
            ));
        }
        params.push(Param {
            name: p.name.clone(),
            kind: kind(&o.id, &what, &p.r#type, p.range.as_ref(), target)?,
            capacity: p.capacity,
        });
    }
    let what = format!("the result of {name}");
    Ok(OperationView {
        operation: o.id.clone(),
        params,
        result: kind(
            &o.id,
            &what,
            &o.result.r#type,
            o.result.range.as_ref(),
            target,
        )?,
        refuses: o.refuses,
    })
}

/// The scope of a library operation's body, as a class without attributes:
/// expressions in it see only the operation's parameters.
pub fn body_class(op: &Operation) -> Class {
    Class {
        synonyms: Vec::new(),
        id: op.id.clone(),
        name: op.name.clone(),
        r#abstract: false,
        superclass: None,
        attrs: Vec::new(),
        derived: Vec::new(),
        invariants: Vec::new(),
        statemachine: None,
        description: None,
        owners: Vec::new(),
    }
}

/// Whether the model calls an operation: library operations are generated
/// only then (an unused function is a warning on every target).
pub fn is_called(model: &Model, op: &str) -> bool {
    model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|sm| &sm.transitions)
        .flat_map(|t| &t.calls)
        .any(|c| c.operation == op)
}

/// The operations of a model for a fixed-size target, with the kinds of
/// their parameters and results.
pub fn bridges<'a>(model: &'a Model, target: &Target) -> Result<Vec<Bridge<'a>>, CartridgeError> {
    recursion(model, target)?;
    model
        .operations
        .iter()
        .map(|o| {
            let v = operation(o, target)?;
            Ok(Bridge {
                op: o,
                kinds: v.params.into_iter().map(|p| p.kind).collect(),
                result: v.result,
            })
        })
        .collect()
}

fn class(c: &Class, target: &Target) -> Result<ClassView, CartridgeError> {
    if c.superclass.is_some() || c.r#abstract {
        return Err(refuse(
            target,
            Construct::Hierarchy,
            &c.id,
            &format!("the class {}", c.name),
        ));
    }
    // A text test can only read texts, which these targets do not store;
    // a literal alone (`"Ab" starts with a capital letter`) is refused too.
    let tests = |e: &qed_model::ir::Expr| {
        qed_model::expr::any(e, &|x| matches!(x, qed_model::ir::Expr::TextTest { .. }))
            || crate::procedure::makes_text(e)
    };
    let mut conditions: Vec<(&str, &qed_model::ir::Expr)> = c
        .invariants
        .iter()
        .map(|r| (r.id.as_str(), &r.expr))
        .collect();
    if let Some(sm) = &c.statemachine {
        for t in &sm.transitions {
            conditions.extend(t.guard.iter().map(|g| (t.id.as_str(), g)));
            conditions.extend(t.effect.iter().map(|a| (t.id.as_str(), &a.value)));
            conditions.extend(t.afterwards.iter().map(|p| (t.id.as_str(), p)));
        }
    }
    if let Some((id, _)) = conditions.iter().find(|(_, e)| tests(e)) {
        return Err(refuse(target, Construct::Text, id, "a test of a text"));
    }
    // `… are distinct` and `2 to the power of …`: not generated for
    // fixed-size targets yet (step 28c added them for qed's own rules).
    for (kind, what) in [
        (
            true,
            "`are distinct` is not generated for fixed-size targets yet",
        ),
        (
            false,
            "`2 to the power of` is not generated for fixed-size targets yet",
        ),
    ] {
        let found = |x: &qed_model::ir::Expr| match x {
            qed_model::ir::Expr::AllDistinct { .. } => kind,
            qed_model::ir::Expr::PowerOfTwo { .. } => !kind,
            _ => false,
        };
        if let Some((id, _)) = conditions
            .iter()
            .find(|(_, e)| qed_model::expr::any(e, &found))
        {
            return Err(unsupported(id, what));
        }
    }
    // The next element, the words of a text and `is one of` (step 28c
    // added them for qed's own rules).
    let found = |x: &qed_model::ir::Expr| {
        matches!(
            x,
            qed_model::ir::Expr::Consecutive { .. }
                | qed_model::ir::Expr::EachWord { .. }
                | qed_model::ir::Expr::OneOf { .. }
        )
    };
    if let Some((id, _)) = conditions
        .iter()
        .find(|(_, e)| qed_model::expr::any(e, &found))
    {
        return Err(unsupported(
            id,
            "the next element of a list, the words of a text and `is one of` are not generated for fixed-size targets yet",
        ));
    }
    let mut values = Vec::new();
    for a in &c.attrs {
        let what = format!("the {}", words(&a.name));
        if a.kind != AttrKind::Value {
            return Err(refuse(target, Construct::Reference, &a.id, &what));
        }
        // An object contained in this one: its own reason first.
        if matches!(a.r#type, TypeRef::ClassTypeRef { .. }) {
            return Err(refuse(target, Construct::ContainedObject, &a.id, &what));
        }
        // A time has no initial value to give (no literals of times): its
        // own reason comes first.
        if let TypeRef::PrimTypeRef {
            prim: PrimType::Moment | PrimType::Date,
        } = a.r#type
        {
            return Err(refuse(target, Construct::Time, &a.id, &what));
        }
        let refuses = |c: Construct| target.refuses.iter().any(|r| r.construct == c);
        let capacity = match (a.multiplicity.lower, a.multiplicity.upper) {
            (1, Some(1)) => None,
            (0, Some(1)) => return Err(refuse(target, Construct::OptionalValue, &a.id, &what)),
            _ if refuses(Construct::SeveralValues) => {
                return Err(refuse(target, Construct::SeveralValues, &a.id, &what));
            }
            // A list with a maximum: an array and a count; it starts empty.
            (0, Some(n)) => Some(n),
            (k, Some(_)) if k > 0 => {
                return Err(unsupported(
                    &a.id,
                    format!(
                        "{what} holds at least {k} values: a list of a fixed-size target starts empty, and a minimum of values is not generated yet"
                    ),
                ));
            }
            _ => return Err(refuse(target, Construct::UnboundedList, &a.id, &what)),
        };
        if capacity.is_none() && a.initial.is_none() {
            return Err(refuse(target, Construct::MissingInitialValue, &a.id, &what));
        }
        let kind = kind(&a.id, &what, &a.r#type, a.range.as_ref(), target)?;
        values.push(ValueView {
            attribute: a.id.clone(),
            kind,
            capacity,
        });
    }
    let mut events: Vec<EventView> = Vec::new();
    let machine = c.statemachine.as_ref();
    if let Some(m) = machine {
        for t in &m.transitions {
            match events.iter_mut().find(|e| e.name == t.event.name) {
                Some(e) => {
                    let first = m
                        .transitions
                        .iter()
                        .find(|u| u.id == e.transitions[0])
                        .expect("an event's first transition is in its machine");
                    if first.event.params != t.event.params {
                        return Err(unsupported(
                            &t.id,
                            format!(
                                "the event `{}` has other parameters (or ranges) in another transition",
                                e.name
                            ),
                        ));
                    }
                    e.transitions.push(t.id.clone());
                }
                None => {
                    let mut params = Vec::new();
                    for p in &t.event.params {
                        let what = format!("the parameter {}", words(&p.name));
                        params.push(Param {
                            name: p.name.clone(),
                            kind: kind(&t.id, &what, &p.r#type, p.range.as_ref(), target)?,
                            capacity: None,
                        });
                    }
                    events.push(EventView {
                        name: t.event.name.clone(),
                        params,
                        transitions: vec![t.id.clone()],
                    });
                }
            }
        }
    }
    Ok(ClassView {
        class: c.id.clone(),
        values,
        machine: machine.map(|m| m.id.clone()),
        events,
    })
}

/// The kind of a value (attribute or parameter), or why it cannot be stored.
fn kind(
    element: &str,
    what: &str,
    t: &TypeRef,
    range: Option<&qed_model::ir::Range>,
    target: &Target,
) -> Result<Kind, CartridgeError> {
    match t {
        TypeRef::PrimTypeRef {
            prim: PrimType::Int,
        } => {
            let r =
                range.ok_or_else(|| refuse(target, Construct::UnrangedInteger, element, what))?;
            if r.min < INT32_MIN || r.max > INT32_MAX {
                return Err(refuse(target, Construct::WideRange, element, what));
            }
            Ok(Kind::IntKind {
                range: Range {
                    min: r.min,
                    max: r.max,
                },
            })
        }
        TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        } => Ok(Kind::BoolKind),
        TypeRef::EnumTypeRef { target: e } => Ok(Kind::EnumKind {
            enumeration: e.clone(),
        }),
        TypeRef::PrimTypeRef {
            prim: PrimType::Decimal,
        } => Err(refuse(target, Construct::Decimal, element, what)),
        TypeRef::PrimTypeRef {
            prim: PrimType::String,
        } => Err(refuse(target, Construct::Text, element, what)),
        TypeRef::PrimTypeRef { prim: PrimType::Id } => {
            Err(refuse(target, Construct::Identifier, element, what))
        }
        TypeRef::PrimTypeRef {
            prim: PrimType::Moment | PrimType::Date,
        } => Err(refuse(target, Construct::Time, element, what)),
        TypeRef::ClassTypeRef { .. } => Err(refuse(target, Construct::Reference, element, what)),
    }
}

/// The classes of a model for a fixed-size target: its bounded view, with
/// the view's ids resolved to the model's elements.
pub fn classes<'a>(
    model: &'a Model,
    target: &Target,
) -> Result<Vec<BoundedClass<'a>>, CartridgeError> {
    let view = view(model, target)?;
    Ok(view
        .classes
        .into_iter()
        .map(|cv| {
            let class = model
                .classes
                .iter()
                .find(|c| c.id == cv.class)
                .expect("the view's classes are the model's");
            let machine = class.statemachine.as_ref();
            let values = cv
                .values
                .into_iter()
                .map(|v| {
                    let attr = class
                        .attrs
                        .iter()
                        .find(|a| a.id == v.attribute)
                        .expect("the view's values are the class's attributes");
                    Value {
                        attr,
                        kind: v.kind,
                        initial: attr.initial.as_ref(),
                        capacity: v.capacity,
                    }
                })
                .collect();
            let events = cv
                .events
                .into_iter()
                .map(|e| {
                    let transitions: Vec<&Transition> = e
                        .transitions
                        .iter()
                        .map(|id| {
                            machine
                                .and_then(|m| m.transitions.iter().find(|t| &t.id == id))
                                .expect("the view's transitions are the machine's")
                        })
                        .collect();
                    Event {
                        name: e.name,
                        params: &transitions[0].event.params,
                        kinds: e.params.into_iter().map(|p| p.kind).collect(),
                        transitions,
                    }
                })
                .collect();
            BoundedClass {
                class,
                values,
                machine,
                events,
            }
        })
        .collect())
}

impl Event<'_> {
    /// Whether some state has transitions on this event that all have
    /// conditions: then the event can be refused.
    pub fn refusable(&self) -> bool {
        self.transitions.iter().any(|t| {
            t.calls.iter().any(|c| c.refuse)
                || t.guard.is_some()
                    && !self
                        .transitions
                        .iter()
                        .any(|u| u.source == t.source && u.guard.is_none())
        })
    }

    /// Whether a parameter is read by a condition or an effect (or checked
    /// against its range).
    pub fn uses(&self, p: &Parameter) -> bool {
        p.range.is_some()
            || self.transitions.iter().any(|t| {
                t.guard.as_ref().is_some_and(|g| uses_param(g, &p.name))
                    || t.effect.iter().any(|a| uses_param(&a.value, &p.name))
                    || t.updates
                        .iter()
                        .any(|u| u.value.as_ref().is_some_and(|v| uses_param(v, &p.name)))
                    || t.calls
                        .iter()
                        .any(|c| c.args.iter().any(|a| uses_param(a, &p.name)))
            })
    }
}

impl BoundedClass<'_> {
    /// The name of a state of the class's machine, by its id.
    pub fn state_name<'s>(&'s self, id: &'s str) -> &'s str {
        self.machine
            .and_then(|m| m.states.iter().find(|st| st.id == id))
            .map_or(id, |st| st.name.as_str())
    }
}

/// A query on a fixed-size target: the elements of a list of a class that
/// meet a condition (step 24), with the kinds of its parameters.
pub struct BoundedQuery<'a> {
    pub query: &'a Query,
    /// The class whose list is read, by id.
    pub class: &'a str,
    /// The list attribute, by id.
    pub list: &'a str,
    pub kinds: Vec<Kind>,
}

/// The queries of a model for a fixed-size target. A finder (`each Order`)
/// selects stored objects, which such a target does not have: refused.
pub fn queries<'a>(
    model: &'a Model,
    target: &Target,
) -> Result<Vec<BoundedQuery<'a>>, CartridgeError> {
    recursion(model, target)?;
    model
        .queries
        .iter()
        .map(|q| {
            if q.follows.is_some() {
                return Err(unsupported(
                    &q.id,
                    "a query that follows an association reaches stored objects, which a fixed-size target does not have: query a list of a class instead",
                ));
            }
            let (Some(class), Some(list)) = (&q.context, &q.list) else {
                return Err(unsupported(
                    &q.id,
                    "a finder selects stored objects, which a fixed-size target does not have: query a list of a class instead",
                ));
            };
            if q.ordering.is_some() {
                return Err(unsupported(
                    &q.id,
                    "sorting the answers needs storage for them, which a fixed-size target does not give: leave the order of the list",
                ));
            }
            if q.projection.is_some() || q.distinct {
                return Err(unsupported(
                    &q.id,
                    "the elements of a list are values: they have no attributes, and giving each once needs storage",
                ));
            }
            let kinds = q
                .params
                .iter()
                .map(|p| {
                    kind(
                        &q.id,
                        &format!("the {}", words(&p.name)),
                        &p.r#type,
                        p.range.as_ref(),
                        target,
                    )
                })
                .collect::<Result<_, _>>()?;
            Ok(BoundedQuery {
                query: q,
                class,
                list,
                kinds,
            })
        })
        .collect()
}

pub fn uses_param(e: &Expr, name: &str) -> bool {
    qed_model::expr::uses_param(e, name)
}

/// IR name back to model words: `alarmCount` becomes `alarm count`.
pub fn words(name: &str) -> String {
    qed_model::naming::words(name)
}

/// A number as the model writes it: `negative 40`.
pub fn words_num(v: i64) -> String {
    if v < 0 {
        format!("negative {}", v.unsigned_abs())
    } else {
        v.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets;
    use qed_model::target::Construct;

    fn model(text: &str) -> Model {
        qed_model::tuml::parse(text).unwrap()
    }

    #[test]
    fn refusals_give_the_reason_the_target_model_states() {
        let m = model("Model M, version 1.\n\nA Tank has:\n  - level: decimal, initially 0\n");
        for t in [targets::c(), targets::rust(), targets::systemverilog()] {
            let stated = &t
                .refuses
                .iter()
                .find(|r| r.construct == Construct::Decimal)
                .unwrap()
                .reason;
            match view(&m, t) {
                Err(CartridgeError::Unsupported { element, reason }) => {
                    assert_eq!(element, "Tank.level");
                    assert_eq!(reason, format!("the level {stated}"));
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
        }
    }

    #[test]
    fn the_view_names_elements_by_id() {
        let m = model(
            "Model M, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 9, initially 0\n  - lit: boolean, initially false\n\nState machine Life for a Lamp:\n  - states: Off (initial), Lit\n  - on press with step (integer from 1 to 3), Off becomes Lit\n",
        );
        let v = view(&m, targets::c()).unwrap();
        assert_eq!((v.model.as_str(), v.target.as_str()), ("M", "C"));
        let c = &v.classes[0];
        assert_eq!(c.class, "Lamp");
        assert_eq!(c.values[0].attribute, "Lamp.level");
        assert_eq!(
            c.values[0].kind,
            Kind::IntKind {
                range: Range { min: 0, max: 9 }
            }
        );
        assert_eq!(c.values[1].kind, Kind::BoolKind);
        assert_eq!(c.machine.as_deref(), Some("Lamp.Life"));
        assert_eq!(c.events[0].name, "press");
        assert_eq!(
            c.events[0].params[0].kind,
            Kind::IntKind {
                range: Range { min: 1, max: 3 }
            }
        );
    }
}

#[cfg(test)]
mod text_tests {
    #[test]
    fn a_text_test_is_refused_with_the_text_construct() {
        let m = qed_model::tuml::parse(
            "Model M, version 1.\n\nA Counter has:\n  - count: integer from 0 to 9, initially 0\n\nRule \"r\" for a Counter:\n  \"Ab\" starts with a capital letter.\n",
        )
        .unwrap();
        let e = super::view(&m, crate::targets::c())
            .unwrap_err()
            .to_string();
        assert!(e.contains("a test of a text"), "{e}");
    }
}
