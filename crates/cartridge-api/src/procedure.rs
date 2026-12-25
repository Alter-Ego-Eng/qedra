//! Procedures (step 21a): what each event of a bounded class does,
//! independent of the language that writes it. The shape is generated from
//! `model/self/procedure.tuml`; the transformation from the bounded view is
//! written in qed itself (`model/transformations/procedures.tuml`) and run by
//! `qed_transform`. It decides the meaning of an event once:
//!
//! 1. every parameter with a range is checked first (out of range);
//! 2. the branches are the event's transitions, tried in order: the first
//!    whose source is the object's state and whose condition holds is taken;
//! 3. when none is taken, the event is refused in the states where every
//!    transition on it has a condition, and not allowed in every other;
//! 4. a branch reads the object as it was before the event, and its result
//!    is kept only if the ranges and the rules hold (rule broken otherwise).
//!
//! Each branch carries what it does as [`Value`]s, independent of the
//! language (step 21c): its condition, its writes, list updates and calls,
//! and its postcondition. Printers translate values; they never read the
//! model's transitions to decide what an event does.
//!
//! The C, `no_std` Rust and SystemVerilog cartridges print procedures;
//! `qed-sim` interprets them back to back with the model, on every model.
//! [`oracle`] is the same transformation written by hand in Rust, kept only
//! to test the one written in qed.

use std::sync::LazyLock;

use qed_model::ir::{BinaryOp, Expr, Model, UnaryOp};
use qed_model::target::Target;
use qed_model::transformation::Transformation;
use qed_model::tuml;

pub use qed_model::procedure::{
    Alternative, Argument, Bounds, Branch, Computation, Fold, Invocation, Machine, Operator,
    Procedure, Procedures, Rule, Selection, Update, Value, Write,
};

use crate::CartridgeError;
use crate::bounded::{self, BoundedClass};

/// The procedure transformation, parsed once; its metamodels are
/// [`qed_model::metamodels`]: Bounded and Qed, then Procedure.
static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!(
        "../../../model/transformations/procedures.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/procedures.tuml: {e}"))
});

/// The procedures of a model for a target, after the target's rewrites
/// (step 21d), or the first construct the target cannot store.
pub fn procedures(model: &Model, target: &Target) -> Result<Procedures, CartridgeError> {
    crate::rewrite::procedures(model, target, transformed(model, target)?)
}

/// The procedures of a model for a target as the transformation gives them,
/// before the target's rewrites.
pub fn transformed(model: &Model, target: &Target) -> Result<Procedures, CartridgeError> {
    let view = bounded::view(model, target)?;
    use qed_model::metamodels;
    let json = |v: serde_json::Result<serde_json::Value>| {
        v.map_err(|e| CartridgeError::Transformation(e.to_string()))
    };
    let out = qed_transform::run(
        &TRANSFORMATION,
        &[metamodels::bounded(), metamodels::qed()],
        metamodels::procedure(),
        &[
            json(serde_json::to_value(&view))?,
            json(serde_json::to_value(model))?,
        ],
    )
    .map_err(CartridgeError::Transformation)?;
    serde_json::from_value(out).map_err(|e| CartridgeError::Transformation(e.to_string()))
}

/// The procedures of one class with a state machine.
pub fn machine(
    model: &Model,
    target: &Target,
    c: &BoundedClass<'_>,
) -> Result<Option<Machine>, CartridgeError> {
    Ok(procedures(model, target)?
        .machines
        .into_iter()
        .find(|m| m.class == c.class.id))
}

/// Whether the event can be refused: in a refused state, or by a call.
pub fn refusable(p: &Procedure) -> bool {
    p.calls_refuse || !p.refused.is_empty()
}

/// The argument of a parameter, by name.
pub fn argument<'p>(p: &'p Procedure, name: &str) -> Option<&'p Argument> {
    p.arguments.iter().find(|a| a.name == name)
}

/// Every name a value reads (parameters, elements, variables), in order,
/// with repeats.
pub fn names<'v>(v: &'v Value, f: &mut impl FnMut(&'v str)) {
    if let Value::Name { name } = v {
        f(name);
    }
    for c in v.children() {
        names(c, f);
    }
}

/// The names a value reads that no loop, sum or rounds inside it binds, in
/// order (with repeats): what a function computing the value must be given.
pub fn free_names<'v>(v: &'v Value, f: &mut impl FnMut(&'v str)) {
    free_in(v, &mut Vec::new(), f);
}

/// [`free_names`] with the names bound around `v`.
fn free_in<'v>(v: &'v Value, bound: &mut Vec<&'v str>, f: &mut impl FnMut(&'v str)) {
    match v {
        Value::Name { name } => {
            if !bound.contains(&name.as_str()) {
                f(name);
            }
        }
        Value::Exists {
            variable,
            condition,
            ..
        }
        | Value::ForAll {
            variable,
            condition,
            ..
        } => free_within(variable, &[condition], bound, f),
        Value::Loop {
            variable: Some(variable),
            condition: Some(condition),
            ..
        } => free_within(variable, &[condition], bound, f),
        Value::Accumulate {
            variable, value, ..
        } => free_within(variable, &[value], bound, f),
        // The start is read before the rounds: their variable is not yet
        // bound there.
        Value::Repeat {
            var,
            start,
            step,
            stop,
            ..
        } => {
            free_in(start, bound, f);
            free_within(var, &[step, stop], bound, f);
        }
        _ => {
            for c in v.children() {
                free_in(c, bound, f);
            }
        }
    }
}

/// The names `inner` reads with `x` bound.
fn free_within<'v>(
    x: &'v str,
    inner: &[&'v Value],
    bound: &mut Vec<&'v str>,
    f: &mut impl FnMut(&'v str),
) {
    bound.push(x);
    for c in inner {
        free_in(c, bound, f);
    }
    bound.pop();
}

/// An expression of the model as a value of procedures: what the
/// transformation's mappings from expressions do, for the printers of
/// models that have no procedures (services).
pub fn lower(e: &Expr) -> Value {
    let b = |e: &Expr| Box::new(lower(e));
    match e {
        Expr::BoolLit { value } => Value::Truth { value: *value },
        Expr::IntLit { value } => Value::Constant { value: *value },
        Expr::DecimalLit { value } => Value::Fraction {
            value: value.clone(),
        },
        Expr::StringLit { value } => Value::Text {
            value: value.clone(),
        },
        Expr::EnumLit { literal } => Value::Literal {
            literal: literal.clone(),
        },
        Expr::AttrRef { attr } => Value::Field {
            attribute: attr.clone(),
        },
        Expr::Before { attr } => Value::Earlier {
            attribute: attr.clone(),
        },
        // Services refuse navigation before they lower anything
        // (`refuse_navigation`); fixed-size targets have no class types.
        // An attribute of an object reached through associations (step
        // 28d): an input of the event, read before it like a parameter; the
        // cartridge's scope says where it is (`customer.blocked`).
        Expr::Member { object, attr } if linked_path(object).is_some() => Value::Name {
            name: linked_input(&linked_path(object).expect("checked"), attr),
        },
        // An attribute of an object of a list reached through an association,
        // named in a quantifier (step 28d): `^order/Order.total`.
        Expr::Member { object, attr } if matches!(**object, Expr::ParamRef { .. }) => {
            let Expr::ParamRef { name } = &**object else {
                unreachable!("matched")
            };
            Value::Name {
                name: format!("^{name}/{attr}"),
            }
        }
        Expr::Member { attr, .. } => {
            unreachable!("navigation to {attr} is refused before lowering")
        }
        // Whether an optional value is given (the bounded view refuses
        // optional values, `Construct::OptionalValue`): an input the
        // cartridge's scope answers, `?yes:Contact.age`.
        Expr::Presence { value, present } => Value::Name {
            name: presence_input(&optional_input(value), *present),
        },
        // The bounded view refuses text tests (`Construct::Text`).
        Expr::TextTest { .. } => unreachable!("text tests are refused before lowering"),
        // Fixed-size targets refuse class hierarchies, services kind tests
        // (`refuse_navigation`).
        Expr::KindTest { .. } => unreachable!("kind tests are refused before lowering"),
        Expr::Reachable { edges, .. } => {
            unreachable!("reachability through {edges} is refused before lowering")
        }
        Expr::ElementsOf { list, .. } => {
            unreachable!("the list {list} of another object is refused before lowering")
        }
        // Only operations over objects read the parts of one; generators
        // refuse such operations (their parameters are objects).
        Expr::Parts { .. } => unreachable!("the parts of an object are refused before lowering"),
        Expr::EndOf { list, which } => Value::Item {
            list: list.clone(),
            last: *which == qed_model::ir::ListEnd::Last,
        },
        // Texts made from texts are refused by `refuse_made_texts`.
        Expr::Concat { .. } | Expr::Slice { .. } | Expr::Lowercase { .. } | Expr::Spell { .. } => {
            unreachable!("texts made from texts are refused before lowering")
        }
        // Pairs are over lists of objects, which these targets refuse.
        Expr::Distinct { list, .. } => {
            unreachable!("the pairs of the list {list} are refused before lowering")
        }
        Expr::AllDistinct { .. } => {
            unreachable!("`are distinct` is refused before lowering")
        }
        Expr::Consecutive { .. } | Expr::EachWord { .. } | Expr::OneOf { .. } => {
            unreachable!(
                "the next element, the words of a text and `is one of` are refused before lowering"
            )
        }
        Expr::PowerOfTwo { .. } => {
            unreachable!("`2 to the power of` is refused before lowering")
        }
        // `qed_model::formulas::expand` writes a formula, its whole powers,
        // `abs`, `min` and `max` with what the language has; the rest is
        // refused (`refuse_made_texts`).
        Expr::Formula { .. } | Expr::Apply { .. } => {
            unreachable!("formulas are expanded or refused before lowering")
        }
        Expr::Linked { .. } | Expr::LinkedFrom { .. } => {
            unreachable!("an object, not one of its values, is refused before lowering")
        }
        // The objects of an end holding a list (step 28d): an input of the
        // handler, `@@Places.orders`.
        Expr::LinkedCount { end } => Value::Count {
            list: list_input(end),
        },
        Expr::LinkedEach {
            all: true,
            var,
            end,
            body,
        } => Value::ForAll {
            variable: var.clone(),
            list: list_input(end),
            condition: b(body),
        },
        Expr::LinkedEach { var, end, body, .. } => Value::Exists {
            variable: var.clone(),
            list: list_input(end),
            condition: b(body),
        },
        Expr::LinkedSum { var, end, value } => Value::Accumulate {
            variable: var.clone(),
            list: list_input(end),
            value: b(value),
            bounds: None,
            sum_bounds: None,
        },
        // `qed_codegen` expands derived values before any cartridge runs.
        Expr::DerivedRef { derived } => {
            unreachable!("derived value {derived} not expanded before generation")
        }
        // `qed_model::lowering` expands calls of library operations into
        // their cases; only those of an operation that calls itself are
        // left, which fixed-size targets refuse (`bounded::recursion`).
        Expr::Accumulate { var, list, value } => Value::Accumulate {
            variable: var.clone(),
            list: list.clone(),
            value: b(value),
            bounds: None,
            sum_bounds: None,
        },
        Expr::Repeat {
            var,
            start,
            step,
            stop,
            rounds,
        } => Value::Repeat {
            var: var.clone(),
            start: b(start),
            step: b(step),
            stop: b(stop),
            rounds: *rounds,
            start_bounds: None,
            variable_bounds: None,
            stop_bounds: None,
        },
        Expr::Invoke { operation, args } => Value::Apply {
            operation: operation.clone(),
            arguments: args.iter().map(lower).collect(),
        },
        Expr::ParamRef { name } => Value::Name { name: name.clone() },
        Expr::Unary { op, operand } => Value::Unary {
            operator: match op {
                UnaryOp::Not => Operator::Not,
                UnaryOp::Neg => Operator::Neg,
            },
            operand: b(operand),
        },
        Expr::Binary { op, lhs, rhs } => Value::Binary {
            operator: operator(op),
            left: b(lhs),
            right: b(rhs),
        },
        // A conversion is exact: the value times its factor.
        Expr::Convert { value, factor, .. } => Value::Binary {
            operator: operator(&BinaryOp::Mul),
            left: b(value),
            right: Box::new(Value::Constant { value: *factor }),
        },
        Expr::Count { list } => Value::Count { list: list.clone() },
        Expr::Sum { list } => Value::Total { list: list.clone() },
        Expr::Extreme {
            list,
            extremum,
            empty,
        } => Value::Pick {
            list: list.clone(),
            largest: *extremum == qed_model::ir::Extremum::Largest,
            empty: *empty,
        },
        Expr::Length { text } => Value::Length { text: b(text) },
        Expr::Contains { text, part } => Value::Contains {
            text: b(text),
            part: b(part),
        },
        Expr::Exists { var, list, body } => Value::Exists {
            variable: var.clone(),
            list: list.clone(),
            condition: b(body),
        },
        Expr::ForAll { var, list, body } => Value::ForAll {
            variable: var.clone(),
            list: list.clone(),
            condition: b(body),
        },
        Expr::Choice {
            condition,
            chosen,
            other,
        } => Value::Choice {
            condition: b(condition),
            chosen: b(chosen),
            other: b(other),
        },
    }
}

fn operator(op: &BinaryOp) -> Operator {
    match op {
        BinaryOp::Add => Operator::Add,
        BinaryOp::Sub => Operator::Sub,
        BinaryOp::Mul => Operator::Mul,
        BinaryOp::Eq => Operator::Eq,
        BinaryOp::Ne => Operator::Ne,
        // Times never reach a procedure (fixed-size targets refuse them),
        // and order as numbers would.
        BinaryOp::Lt | BinaryOp::Earlier => Operator::Lt,
        BinaryOp::Le => Operator::Le,
        BinaryOp::Gt | BinaryOp::Later => Operator::Gt,
        BinaryOp::Ge => Operator::Ge,
        BinaryOp::And => Operator::And,
        BinaryOp::Or => Operator::Or,
        BinaryOp::Div | BinaryOp::Pow => {
            unreachable!("quotients and powers are expanded or refused before lowering")
        }
    }
}

/// The values a value is made of, in order (generated from the
/// metamodel, `Value::children`, step 32d).
pub fn children(v: &Value) -> Vec<&Value> {
    v.children()
}

/// Whether a value, or one it is made of, meets `p`.
pub fn any(v: &Value, p: &impl Fn(&Value) -> bool) -> bool {
    p(v) || children(v).into_iter().any(|c| any(c, p))
}

/// Whether a value reads a name (an argument or a quantifier's element).
pub fn uses_name(v: &Value, name: &str) -> bool {
    any(v, &|x| matches!(x, Value::Name { name: n } if n == name))
}

/// Whether a value reads a list attribute (aggregates and quantifiers).
pub fn reads_lists(v: &Value) -> bool {
    any(v, &|x| {
        matches!(
            x,
            Value::Count { .. }
                | Value::Total { .. }
                | Value::Exists { .. }
                | Value::ForAll { .. }
                | Value::Element { .. }
                | Value::Loop { .. }
        )
    })
}

/// Every value a branch reads before the event: its condition, then the
/// values it writes, adds and passes, in order (not the postcondition).
pub fn reads(b: &Branch) -> Vec<&Value> {
    let mut out: Vec<&Value> = b.condition.iter().collect();
    out.extend(b.writes.iter().map(|w| &w.value));
    out.extend(b.updates.iter().filter_map(|u| u.value.as_ref()));
    out.extend(b.calls.iter().flat_map(|c| c.arguments.iter()));
    for s in &b.stores {
        out.extend(s.when.iter());
        out.push(&s.value);
    }
    out
}

/// The same transformation written by hand in Rust: the oracle that the one
/// written in qed is tested against, on every model of the repository.
pub mod oracle {
    use std::collections::BTreeSet;

    use super::{
        Alternative, Argument, Bounds, Branch, Computation, Invocation, Machine, Procedure,
        Procedures, Rule, Selection, Update, Write, lower as value,
    };

    use qed_model::ir::{Model, Transition};
    use qed_model::target::Target;

    use crate::CartridgeError;
    use crate::bounded::{self, BoundedClass, Event};

    /// The procedure of one event.
    pub fn procedure(e: &Event<'_>) -> Procedure {
        let arguments = e
            .params
            .iter()
            .map(|p| Argument {
                name: p.name.clone(),
                read: e.uses(p),
                range: p.range.as_ref().map(|r| Bounds {
                    min: r.min,
                    max: r.max,
                }),
            })
            .collect();
        let branches = e.transitions.iter().map(|t| branch(t)).collect::<Vec<_>>();
        // States with a guarded branch and no unguarded one, in the order of
        // their first branch.
        let unguarded: BTreeSet<&str> = branches
            .iter()
            .filter(|b| !b.guarded)
            .map(|b| b.source.as_str())
            .collect();
        let mut refused: Vec<String> = Vec::new();
        for b in &branches {
            if b.guarded && !unguarded.contains(b.source.as_str()) && !refused.contains(&b.source) {
                refused.push(b.source.clone());
            }
        }
        Procedure {
            event: e.name.clone(),
            arguments,
            branches,
            refused,
            calls_refuse: e
                .transitions
                .iter()
                .any(|t| t.calls.iter().any(|c| c.refuse)),
        }
    }

    /// The branch of one transition, with all it does.
    pub fn branch(t: &Transition) -> Branch {
        Branch {
            transition: t.id.clone(),
            source: t.source.clone(),
            target: t.target.clone(),
            guarded: t.guard.is_some(),
            condition: t.guard.as_ref().map(value),
            writes: t
                .effect
                .iter()
                .map(|a| Write {
                    attribute: a.target.clone(),
                    value: value(&a.value),
                })
                .collect(),
            updates: t
                .updates
                .iter()
                .map(|u| Update {
                    list: u.target.clone(),
                    value: u.value.as_ref().map(value),
                })
                .collect(),
            calls: t
                .calls
                .iter()
                .map(|c| Invocation {
                    attribute: c.target.clone(),
                    operation: c.operation.clone(),
                    arguments: c.args.iter().map(value).collect(),
                    refuse: c.refuse,
                })
                .collect(),
            afterwards: t.afterwards.as_ref().map(value),
            stores: Vec::new(),
        }
    }

    /// The procedures of a class with a state machine.
    pub fn machine(c: &BoundedClass<'_>) -> Option<Machine> {
        let m = c.machine?;
        Some(Machine {
            class: c.class.id.clone(),
            machine: m.id.clone(),
            procedures: c.events.iter().map(procedure).collect(),
        })
    }

    /// The procedures of a model for a target, or the first construct the target
    /// cannot store.
    pub fn procedures(model: &Model, target: &Target) -> Result<Procedures, CartridgeError> {
        let classes = bounded::classes(model, target)?;
        Ok(Procedures {
            model: model.name.clone(),
            target: target.name.clone(),
            machines: classes.iter().filter_map(machine).collect(),
            rules: classes
                .iter()
                .flat_map(|c| {
                    c.class.invariants.iter().map(|i| Rule {
                        class: c.class.id.clone(),
                        rule: i.id.clone(),
                        name: i.name.clone(),
                        value: value(&i.expr),
                    })
                })
                .collect(),
            selections: model
                .queries
                .iter()
                .filter(|q| q.context.is_some() && q.list.is_some() && q.follows.is_none())
                .map(|q| Selection {
                    query: q.id.clone(),
                    class: q.context.clone().unwrap_or_default(),
                    list: q.list.clone().unwrap_or_default(),
                    element: q.element.clone().unwrap_or_default(),
                    condition: q.condition.as_ref().map(value),
                    positions: Vec::new(),
                })
                .collect(),
            computations: model
                .operations
                .iter()
                .filter(|o| !o.cases.is_empty())
                .map(|o| Computation {
                    operation: o.id.clone(),
                    cases: o
                        .cases
                        .iter()
                        .map(|c| Alternative {
                            condition: c.condition.as_ref().map(value),
                            result: c.result.as_ref().map(value),
                        })
                        .collect(),
                })
                .collect(),
        })
    }
}

/// The far ends followed from this object to reach `e`, in order, when `e`
/// is `the customer`, `the country of the customer`, … (step 28d).
pub fn linked_path(e: &Expr) -> Option<Vec<String>> {
    match e {
        Expr::Linked { end } => Some(vec![end.clone()]),
        Expr::LinkedFrom { object, end } => {
            let mut p = linked_path(object)?;
            p.push(end.clone());
            Some(p)
        }
        _ => None,
    }
}

/// Whether an object reached through associations is used other than to
/// read one of its values. In a finder (`finder`), an end of the selected
/// class compared with an object given as a parameter (`the team is equal
/// to the wanted`) is its foreign key compared with the parameter's id.
fn stray_links(e: &Expr, finder: bool) -> bool {
    match e {
        Expr::Member { object, .. } if linked_path(object).is_some() => false,
        // Whether the object is there (`the assignee is present`).
        Expr::Presence { value, .. } if linked_path(value).is_some() => false,
        _ if finder && end_comparison(e).is_some() => false,
        Expr::Linked { .. } | Expr::LinkedFrom { .. } => true,
        _ => qed_model::expr::children(e)
            .into_iter()
            .any(|c| stray_links(c, finder)),
    }
}

/// An end of the object compared with a parameter (`the team is equal to
/// the wanted`, either way round): the end, the parameter's name, and
/// whether the comparison is an equality.
pub fn end_comparison(e: &Expr) -> Option<(&str, &str, bool)> {
    let Expr::Binary { op, lhs, rhs } = e else {
        return None;
    };
    let equal = match op {
        qed_model::ir::BinaryOp::Eq => true,
        qed_model::ir::BinaryOp::Ne => false,
        _ => return None,
    };
    match (lhs.as_ref(), rhs.as_ref()) {
        (Expr::Linked { end }, Expr::ParamRef { name })
        | (Expr::ParamRef { name }, Expr::Linked { end }) => Some((end, name, equal)),
        _ => None,
    }
}

/// What an optional value read in an expression is, as the cartridge's
/// scope names it: an attribute of the object (`Contact.age`), a value of
/// an object reached through associations (`@Assigns.assignee/Person.away`),
/// or that object itself (`@Assigns.assignee`).
pub fn optional_input(e: &Expr) -> String {
    match e {
        Expr::AttrRef { attr } => attr.clone(),
        Expr::Member { object, attr } if linked_path(object).is_some() => {
            linked_input(&linked_path(object).expect("checked"), attr)
        }
        _ => match linked_path(e) {
            Some(path) => format!("@{}", path.join(">")),
            None => unreachable!("only values and objects are present or absent"),
        },
    }
}

/// The name under which whether an optional value is given is an input of
/// the expression: `?yes:Contact.age`, `?no:@Assigns.assignee`.
pub fn presence_input(input: &str, present: bool) -> String {
    format!("?{}:{input}", if present { "yes" } else { "no" })
}

/// The optional value and whether it must be given, or `None`.
pub fn parse_presence_input(name: &str) -> Option<(String, bool)> {
    let (which, input) = name.strip_prefix('?')?.split_once(':')?;
    Some((input.to_string(), which == "yes"))
}

/// The name under which the objects of an end holding a list are an input
/// of the handler: `@@Places.orders`.
pub fn list_input(end: &str) -> String {
    format!("@@{end}")
}

/// The ends holding a list whose objects the expression reads, once each.
pub fn list_ends(e: &Expr, out: &mut Vec<String>) {
    if let Expr::LinkedCount { end } | Expr::LinkedEach { end, .. } | Expr::LinkedSum { end, .. } =
        e
        && !out.contains(end)
    {
        out.push(end.clone());
    }
    for c in qed_model::expr::children(e) {
        list_ends(c, out);
    }
}

/// An attribute of another object read in the expression other than through
/// an association followed to one object, or an element of a list of
/// objects reached through one (`bound`: the names the quantifiers over
/// such lists give).
fn stray_members(e: &Expr, bound: &mut Vec<String>) -> bool {
    match e {
        Expr::Member { object, .. } if linked_path(object).is_some() => false,
        Expr::Member { object, .. } if matches!(&**object, Expr::ParamRef { name } if bound.contains(name)) => {
            false
        }
        Expr::Member { .. } => true,
        Expr::LinkedEach { var, body, .. }
        | Expr::LinkedSum {
            var, value: body, ..
        } => {
            bound.push(var.clone());
            let stray = stray_members(body, bound);
            bound.pop();
            stray
        }
        _ => qed_model::expr::children(e)
            .into_iter()
            .any(|c| stray_members(c, bound)),
    }
}

/// The name under which a value of an object reached through associations
/// is an input of the event: `@Places.customer>Lives.country/Country.code`.
pub fn linked_input(path: &[String], attr: &str) -> String {
    format!("@{}/{attr}", path.join(">"))
}

/// The path and attribute of such an input, or `None` for a parameter.
pub fn parse_linked_input(name: &str) -> Option<(Vec<String>, String)> {
    let (path, attr) = name.strip_prefix('@')?.split_once('/')?;
    Some((
        path.split('>').map(str::to_string).collect(),
        attr.to_string(),
    ))
}

/// Every object path an expression reads values of, prefixes first: the
/// objects to load before the event, in the order to load them.
pub fn linked_paths(e: &Expr, out: &mut Vec<Vec<String>>) {
    let object = match e {
        Expr::Member { object, .. } => Some(object.as_ref()),
        Expr::Presence { value, .. } if linked_path(value).is_some() => Some(value.as_ref()),
        _ => None,
    };
    if let Some(p) = object.and_then(linked_path) {
        for n in 1..=p.len() {
            if !out.contains(&p[..n].to_vec()) {
                out.push(p[..n].to_vec());
            }
        }
    }
    for c in qed_model::expr::children(e) {
        linked_paths(c, out);
    }
}

/// Services and SQL read one stored record: navigation to another object's
/// attribute (`the source of the transition`) is refused with that reason
/// until the repository reads it (roadmap, step 28d).
pub fn refuse_navigation(model: &qed_model::ir::Model) -> Result<(), crate::CartridgeError> {
    let mut found: Option<(String, &str)> = None;
    // Values of objects reached through associations (step 28d) are read
    // everywhere: the handler loads the objects (a finder reads them in SQL).
    let mut look = |e: &Expr, element: &str, finder: bool| {
        if found.is_some() {
            return;
        }
        let has = |f: &dyn Fn(&Expr) -> bool| qed_model::expr::any(e, &f);
        let reason = if has(&|x| matches!(x, Expr::PowerOfTwo { .. })) {
            "`2 to the power of …` is not generated for services yet"
        } else if has(
            &|x| matches!(x, Expr::ElementsOf { object, .. } if linked_path(object).is_some()),
        ) {
            "a quantifier over a list of an object reached through an association (\"there is a member of the members of the team such that …\") is not generated for services yet (an EXISTS over the parts' table); Firestore stores answer it"
        } else if stray_links(e, finder) {
            "an object reached through an association is used as a whole; services read its values (\"the name of the customer\")"
        } else if has(&|x| matches!(x, Expr::AllDistinct { .. })) {
            "`… are distinct` is not generated for services yet"
        } else if has(&|x| matches!(x, Expr::Consecutive { .. })) {
            "`for each … and the next … of …` is not generated for services yet"
        } else if has(&|x| matches!(x, Expr::EachWord { .. })) {
            "the words of a text are not generated for services yet"
        } else if has(&|x| matches!(x, Expr::OneOf { .. })) {
            "`… is one of …` is not generated for services yet"
        } else if has(&|x| matches!(x, Expr::KindTest { .. })) {
            "a kind test (`the elevation is a ListedElevation`) is not generated for services yet"
        } else if has(&|x| {
            matches!(
                x,
                Expr::ElementsOf { .. }
                    | Expr::Parts { .. }
                    | Expr::Reachable { .. }
                    | Expr::TextTest { .. }
                    | Expr::Distinct { .. }
            )
        }) || stray_members(e, &mut Vec::new())
        {
            "reading an attribute of another object (\"the source of the transition\") is not generated for services yet"
        } else {
            return;
        };
        found = Some((element.to_string(), reason));
    };
    for c in &model.classes {
        for r in &c.invariants {
            look(&r.expr, &r.id, false);
        }
        if let Some(sm) = &c.statemachine {
            for t in &sm.transitions {
                if let Some(g) = &t.guard {
                    look(g, &t.id, false);
                }
                for a in &t.effect {
                    look(&a.value, &t.id, false);
                }
                // Proved by the gate; services do not check it again.
                if let Some(p) = &t.afterwards {
                    look(p, &t.id, false);
                }
            }
        }
    }
    for q in &model.queries {
        if let Some(e) = &q.condition {
            // A finder's condition is SQL, which reads other objects by
            // subqueries; a query of a list gets them from its handler.
            look(e, &q.id, q.selects.is_some());
        }
    }
    match found {
        Some((element, reason)) => Err(crate::CartridgeError::Unsupported {
            element,
            reason: reason.into(),
        }),
        None => Ok(()),
    }
}

/// A rule with parameters (`Rule "…" for a Trace with source (Model):`,
/// step 28c) relates an object to a value given from outside: only qed's own
/// models have them, generated by the self cartridge; other targets refuse
/// them.
pub fn refuse_rule_parameters(model: &qed_model::ir::Model) -> Result<(), crate::CartridgeError> {
    match model
        .classes
        .iter()
        .flat_map(|c| &c.invariants)
        .find(|r| !r.params.is_empty())
    {
        Some(r) => Err(crate::CartridgeError::Unsupported {
            element: r.id.clone(),
            reason: "a rule with parameters (\"with source (Model)\") relates an object to a value given from outside: only qed's own models (the self cartridge) generate such rules".into(),
        }),
        None => Ok(()),
    }
}

/// Whether the expression makes a text from texts (`followed by`, `the
/// characters … of`, `the lowercase of`, `(the concatenation, …)`, step
/// 35e).
pub fn makes_text(e: &Expr) -> bool {
    qed_model::expr::any(e, &|x| {
        matches!(
            x,
            Expr::Concat { .. } | Expr::Slice { .. } | Expr::Lowercase { .. } | Expr::Spell { .. }
        )
    })
}

/// Services and fixed-size targets do not generate texts made from texts
/// (step 35e) yet: the first element that uses one is refused with that
/// reason.
pub fn refuse_made_texts(model: &qed_model::ir::Model) -> Result<(), crate::CartridgeError> {
    refuse_rule_parameters(model)?;
    let mut sites: Vec<(&str, &Expr)> = Vec::new();
    for c in &model.classes {
        sites.extend(c.invariants.iter().map(|r| (r.id.as_str(), &r.expr)));
        sites.extend(c.derived.iter().map(|d| (d.id.as_str(), &d.value)));
        if let Some(sm) = &c.statemachine {
            for t in &sm.transitions {
                sites.extend(t.guard.iter().map(|g| (t.id.as_str(), g)));
                sites.extend(t.effect.iter().map(|a| (t.id.as_str(), &a.value)));
                sites.extend(t.afterwards.iter().map(|p| (t.id.as_str(), p)));
            }
        }
    }
    for q in &model.queries {
        sites.extend(q.condition.iter().map(|e| (q.id.as_str(), e)));
    }
    for o in &model.operations {
        for case in &o.cases {
            sites.extend(case.condition.iter().map(|e| (o.id.as_str(), e)));
            sites.extend(case.result.iter().map(|e| (o.id.as_str(), e)));
        }
    }
    // What formulas need decimals for (step 57, before step 48).
    if let Some((element, what)) = sites
        .iter()
        .find_map(|(id, e)| qed_model::formulas::remaining(e).map(|what| (*id, what)))
    {
        return Err(crate::CartridgeError::Unsupported {
            element: element.to_string(),
            reason: format!("{what}: this target does not generate it yet"),
        });
    }
    match sites.into_iter().find(|(_, e)| makes_text(e)) {
        Some((element, _)) => Err(crate::CartridgeError::Unsupported {
            element: element.to_string(),
            reason: "a text made from texts (\"followed by\", \"the characters … of\", \"the lowercase of\", \"the concatenation\") is not generated for this target yet".into(),
        }),
        None => Ok(()),
    }
}

/// A target that gives each answer alone refuses a query that gives an object
/// beside each (`each use of the uses with its run`).
pub fn refuse_pairs(model: &qed_model::ir::Model, why: &str) -> Result<(), crate::CartridgeError> {
    match model.queries.iter().find(|q| q.joined.is_some()) {
        Some(q) => Err(crate::bounded::unsupported(
            &q.id,
            format!("an object beside each answer (`with its …`) is not generated here yet: {why}"),
        )),
        None => Ok(()),
    }
}

/// A target that gives every answer of a query refuses one in pages: its
/// caller counts on the bound.
pub fn refuse_pages(model: &qed_model::ir::Model, why: &str) -> Result<(), crate::CartridgeError> {
    match model.queries.iter().find(|q| q.page.is_some()) {
        Some(q) => Err(crate::bounded::unsupported(
            &q.id,
            format!("a query in pages is not generated here yet: {why}"),
        )),
        None => Ok(()),
    }
}

/// A target that does not check who may do what refuses a model with
/// rights (roadmap step 36), with `why`: ignoring them would leave open
/// what the model closes. So does one with an attribute that holds the
/// caller who creates the object: anyone could write any name.
pub fn refuse_rights(model: &qed_model::ir::Model, why: &str) -> Result<(), crate::CartridgeError> {
    if let Some(a) = model
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .find(|a| a.creator)
    {
        return Err(crate::bounded::unsupported(
            &a.id,
            format!("`the caller who creates it` is not checked here yet: {why}"),
        ));
    }
    match model.rights.first() {
        Some(r) => Err(crate::bounded::unsupported(
            &r.id,
            format!("the model's rights are not checked here yet: {why}"),
        )),
        None => Ok(()),
    }
}
