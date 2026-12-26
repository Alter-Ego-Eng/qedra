//! Faults made on purpose (roadmap step 62b): every small mistake of a
//! fixed list, made in turn in the procedures of a model, before a target
//! rewrites and prints them. One list serves every target, so the same
//! mistake is given to the C and to the SystemVerilog, whose proofs and
//! derived tests must then find it. A fault that changes nothing a caller
//! can see is not assumed to be one: [`crate::equivalence`] proves it.

use std::collections::BTreeMap;

use qed_cartridge_api::procedure::{Branch, Operator, Procedures, Update, Value, Write};
use qed_cartridge_api::rewrite::{self, Capacities};
use qed_model::ir::{Model, PrimType, TypeRef};

/// What kind of mistake a fault is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    ConditionWeakened,
    ConditionStrengthened,
    ConditionNegated,
    ConditionDropped,
    BoundMoved,
    EffectDropped,
    EffectAdded,
    EffectChanged,
    NextState,
    RuleDropped,
    AnswerChanged,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::ConditionWeakened,
        Kind::ConditionStrengthened,
        Kind::ConditionNegated,
        Kind::ConditionDropped,
        Kind::BoundMoved,
        Kind::EffectDropped,
        Kind::EffectAdded,
        Kind::EffectChanged,
        Kind::NextState,
        Kind::RuleDropped,
        Kind::AnswerChanged,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::ConditionWeakened => "condition weakened",
            Kind::ConditionStrengthened => "condition strengthened",
            Kind::ConditionNegated => "condition negated",
            Kind::ConditionDropped => "condition dropped",
            Kind::BoundMoved => "bound moved by one",
            Kind::EffectDropped => "effect dropped",
            Kind::EffectAdded => "effect added",
            Kind::EffectChanged => "effect with another value",
            Kind::NextState => "wrong next state",
            Kind::RuleDropped => "rule left out",
            Kind::AnswerChanged => "refused answered as not allowed",
        }
    }
}

/// One mistake: where it is, what it is, and the procedures with it.
#[derive(Debug, Clone)]
pub struct Fault {
    /// Its place in the list and its kind, stable for a model.
    pub id: String,
    pub kind: Kind,
    /// The element of the model it is in: a transition, a rule, a query, an
    /// operation, or an event's name for its arguments.
    pub element: String,
    pub what: String,
    pub procedures: Procedures,
}

/// Every fault of the procedures of a model, as the transformation gives
/// them (before the target's rewrites), in a fixed order. Two mistakes that
/// give the same procedures are listed once.
pub fn faults(model: &Model, original: &Procedures) -> Vec<Fault> {
    let mut list = List {
        original,
        out: Vec::new(),
    };
    for (m, machine) in original.machines.iter().enumerate() {
        for (p, procedure) in machine.procedures.iter().enumerate() {
            arguments(&mut list, m, p);
            refused(&mut list, m, p);
            for b in 0..procedure.branches.len() {
                branch(&mut list, model, m, p, b);
            }
        }
    }
    for (r, rule) in original.rules.iter().enumerate() {
        list.add(Kind::RuleDropped, &rule.rule, "the rule left out", |p| {
            p.rules.remove(r);
        });
    }
    for s in 0..original.selections.len() {
        let id = original.selections[s].query.clone();
        if let Some(c) = &original.selections[s].condition {
            for (kind, what, v) in conditions(c) {
                list.add(kind, &id, &what, |p| p.selections[s].condition = v);
            }
        }
    }
    for c in 0..original.computations.len() {
        let id = original.computations[c].operation.clone();
        for a in 0..original.computations[c].cases.len() {
            let case = &original.computations[c].cases[a];
            if let Some(cond) = &case.condition {
                for (kind, what, v) in conditions(cond) {
                    // A case without a condition is the last one: a dropped
                    // condition is one that always holds.
                    let v = v.or(Some(Value::Truth { value: true }));
                    list.add(kind, &id, &what, |p| {
                        p.computations[c].cases[a].condition = v;
                    });
                }
            }
            if let Some(r) = &case.result {
                for (what, v) in others(model, r) {
                    list.add(Kind::EffectChanged, &id, &what, |p| {
                        p.computations[c].cases[a].result = Some(v);
                    });
                }
            }
        }
    }
    list.out
}

struct List<'a> {
    original: &'a Procedures,
    out: Vec<Fault>,
}

impl List<'_> {
    fn add(&mut self, kind: Kind, element: &str, what: &str, change: impl FnOnce(&mut Procedures)) {
        let mut procedures = self.original.clone();
        change(&mut procedures);
        if procedures == *self.original || self.out.iter().any(|f| f.procedures == procedures) {
            return;
        }
        self.out.push(Fault {
            id: format!("{:03}", self.out.len() + 1),
            kind,
            element: element.to_string(),
            what: what.to_string(),
            procedures,
        });
    }
}

/// The range of each argument, each bound moved by one either way.
fn arguments(list: &mut List<'_>, m: usize, p: usize) {
    let procedure = &list.original.machines[m].procedures[p];
    let event = format!("{} {}", list.original.machines[m].class, procedure.event);
    for a in 0..procedure.arguments.len() {
        let argument = &list.original.machines[m].procedures[p].arguments[a];
        if argument.range.is_none() {
            continue;
        }
        let name = argument.name.clone();
        for (what, low, high) in [
            ("lowest one lower", -1, 0),
            ("lowest one higher", 1, 0),
            ("highest one lower", 0, -1),
            ("highest one higher", 0, 1),
        ] {
            let what = format!("the range of {name}: its {what}");
            list.add(Kind::BoundMoved, &event, &what, |x| {
                if let Some(r) = &mut x.machines[m].procedures[p].arguments[a].range {
                    r.min += low;
                    r.max += high;
                }
            });
        }
    }
}

/// Each state where the event is refused, answered as if the event were
/// not allowed there.
fn refused(list: &mut List<'_>, m: usize, p: usize) {
    let procedure = &list.original.machines[m].procedures[p];
    let event = format!("{} {}", list.original.machines[m].class, procedure.event);
    for s in 0..procedure.refused.len() {
        let what = format!(
            "refused in {} answered as not allowed",
            last(&list.original.machines[m].procedures[p].refused[s])
        );
        list.add(Kind::AnswerChanged, &event, &what, |x| {
            x.machines[m].procedures[p].refused.remove(s);
        });
    }
}

fn branch(list: &mut List<'_>, model: &Model, m: usize, p: usize, b: usize) {
    let original: &Branch = &list.original.machines[m].procedures[p].branches[b];
    let original = original.clone();
    let id = original.transition.clone();
    macro_rules! add {
        ($kind:expr, $what:expr, |$b:ident| $change:expr) => {
            list.add($kind, &id, &$what, |x| {
                let $b = &mut x.machines[m].procedures[p].branches[b];
                $change;
            })
        };
    }
    if let Some(c) = original.condition.as_ref().filter(|_| original.guarded) {
        for (kind, what, v) in conditions(c) {
            add!(kind, what, |b| {
                b.guarded = v.is_some();
                b.condition = v;
            });
        }
    }
    for w in 0..original.writes.len() {
        let Write { attribute, value } = &original.writes[w];
        let name = last(attribute);
        add!(Kind::EffectDropped, format!("{name} not set"), |b| {
            b.writes.remove(w);
        });
        for (what, v) in others(model, value) {
            let what = format!("{name} set to another value: {what}");
            add!(Kind::EffectChanged, what, |b| b.writes[w].value = v);
        }
    }
    for u in 0..original.updates.len() {
        let Update { list: l, value } = &original.updates[u];
        let name = last(l);
        let what = match value {
            Some(_) => format!("nothing added to {name}"),
            None => format!("{name} not emptied"),
        };
        add!(Kind::EffectDropped, what, |b| {
            b.updates.remove(u);
        });
        for (what, v) in value.iter().flat_map(|v| others(model, v)) {
            let what = format!("another value added to {name}: {what}");
            add!(Kind::EffectChanged, what, |b| b.updates[u].value = Some(v));
        }
    }
    for c in 0..original.calls.len() {
        let call = &original.calls[c];
        let (name, operation) = (last(&call.attribute), last(&call.operation));
        let what = format!("{name} not set to what {operation} gives");
        add!(Kind::EffectDropped, what, |b| {
            b.calls.remove(c);
        });
        for a in 0..call.arguments.len() {
            for (what, v) in others(model, &call.arguments[a]) {
                let what = format!("{operation} called with another value: {what}");
                add!(Kind::EffectChanged, what, |b| b.calls[c].arguments[a] = v);
            }
        }
    }
    let capacities = rewrite::capacities(model);
    let class = &list.original.machines[m].class;
    let class = model.classes.iter().find(|c| c.id == *class);
    for a in class.iter().flat_map(|c| &c.attrs) {
        let touched = original.writes.iter().any(|w| w.attribute == a.id)
            || original.updates.iter().any(|u| u.list == a.id)
            || original.calls.iter().any(|c| c.attribute == a.id);
        if touched {
            continue;
        }
        if capacities.contains_key(&a.id) {
            add!(Kind::EffectAdded, format!("{} emptied too", a.name), |b| {
                b.updates.push(Update {
                    list: a.id.clone(),
                    value: None,
                });
            });
            continue;
        }
        let read = Value::Field {
            attribute: a.id.clone(),
        };
        let value = match (&a.r#type, &a.range) {
            (
                TypeRef::PrimTypeRef {
                    prim: PrimType::Bool,
                },
                _,
            ) => Value::Unary {
                operator: Operator::Not,
                operand: Box::new(read),
            },
            (TypeRef::EnumTypeRef { target }, _) => {
                let last = model
                    .enums
                    .iter()
                    .find(|e| e.id == *target)
                    .and_then(|e| e.literals.last());
                let Some(l) = last else { continue };
                Value::Literal {
                    literal: l.id.clone(),
                }
            }
            (_, Some(r)) => Value::Constant {
                value: (r.min + 7).min(r.max),
            },
            _ => continue,
        };
        let what = format!("{} set too", a.name);
        add!(Kind::EffectAdded, what, |b| b.writes.push(Write {
            attribute: a.id.clone(),
            value,
        }));
    }
    let machine = class.and_then(|c| c.statemachine.as_ref());
    for s in machine.iter().flat_map(|m| &m.states) {
        let what = format!("the state after is {}", s.name);
        add!(Kind::NextState, what, |b| b.target.clone_from(&s.id));
    }
}

/// The last part of a qualified name.
fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// A condition with each mistake; none when it is dropped.
fn conditions(c: &Value) -> Vec<(Kind, String, Option<Value>)> {
    let mut out = vec![
        (Kind::ConditionDropped, "no condition".to_string(), None),
        (
            Kind::ConditionNegated,
            "the condition negated".to_string(),
            Some(Value::Unary {
                operator: Operator::Not,
                operand: Box::new(c.clone()),
            }),
        ),
    ];
    let mut inside = Vec::new();
    within(c, true, &mut inside);
    out.extend(inside.into_iter().map(|(k, w, v)| (k, w, Some(v))));
    out
}

/// The mistakes inside a condition. `up`: the condition holds more often
/// when this part does (it is under an even number of negations).
fn within(c: &Value, up: bool, out: &mut Vec<(Kind, String, Value)>) {
    let kind = |wider: bool| {
        if wider == up {
            Kind::ConditionWeakened
        } else {
            Kind::ConditionStrengthened
        }
    };
    if let Value::Binary {
        operator,
        left,
        right,
    } = c
    {
        use Operator::{And, Eq, Ge, Gt, Le, Lt, Ne, Or};
        let with = |o: Operator| Value::Binary {
            operator: o,
            left: left.clone(),
            right: right.clone(),
        };
        let (from, to, wider) = match operator {
            Lt => ("less than", Some((Le, "at most")), true),
            Le => ("at most", Some((Lt, "less than")), false),
            Gt => ("greater than", Some((Ge, "at least")), true),
            Ge => ("at least", Some((Gt, "greater than")), false),
            Eq if numeric(left) => ("equal to", Some((Le, "at most")), true),
            And => ("", None, true),
            Or => ("", None, false),
            _ => ("", None, true),
        };
        if let Some((o, word)) = to {
            out.push((kind(wider), format!("{from} read as {word}"), with(o)));
        }
        if matches!(operator, And | Or) {
            let word = if *operator == And { "and" } else { "or" };
            for (side, kept) in [("right", left), ("left", right)] {
                let what = format!("the {side} side of an {word} left out");
                out.push((kind(wider), what, (**kept).clone()));
            }
        }
        if matches!(operator, Lt | Le | Gt | Ge | Eq | Ne) {
            for (d, word) in [(1, "one more"), (-1, "one less")] {
                for (l, side) in [(true, left), (false, right)] {
                    if let Value::Constant { value } = **side {
                        let moved = Box::new(Value::Constant { value: value + d });
                        let v = Value::Binary {
                            operator: operator.clone(),
                            left: if l { moved.clone() } else { left.clone() },
                            right: if l { right.clone() } else { moved },
                        };
                        out.push((Kind::BoundMoved, format!("{value} read as {word}"), v));
                    }
                }
            }
        }
    }
    let up = up
        != matches!(
            c,
            Value::Unary {
                operator: Operator::Not,
                ..
            }
        );
    // Only the parts that are conditions themselves: the sides of a
    // comparison are values.
    let parts = match c {
        Value::Binary {
            operator: Operator::And | Operator::Or,
            ..
        }
        | Value::Unary { .. }
        | Value::Exists { .. }
        | Value::ForAll { .. } => c.children().len(),
        _ => 0,
    };
    for i in 0..parts {
        let mut inner = Vec::new();
        within(c.children()[i], up, &mut inner);
        for (k, w, v) in inner {
            let mut whole = c.clone();
            *whole.children_mut()[i] = v;
            out.push((k, w, whole));
        }
    }
}

/// Whether a value is surely a number.
fn numeric(v: &Value) -> bool {
    matches!(
        v,
        Value::Count { .. } | Value::Total { .. } | Value::Constant { .. }
    ) || matches!(
        v,
        Value::Binary {
            operator: Operator::Add | Operator::Sub | Operator::Mul,
            ..
        }
    )
}

/// Other values than this one, of the same type.
fn others(model: &Model, v: &Value) -> Vec<(String, Value)> {
    let types = Types::of(model);
    let mut out = Vec::new();
    match v {
        Value::Constant { value } => {
            let (d, word) = if *value > 0 {
                (-1, "less")
            } else {
                (1, "more")
            };
            out.push((format!("one {word}"), Value::Constant { value: value + d }));
        }
        Value::Truth { value } => out.push(("the other".into(), Value::Truth { value: !value })),
        Value::Literal { literal } => {
            for e in &model.enums {
                if let Some(i) = e.literals.iter().position(|l| l.id == *literal)
                    && e.literals.len() > 1
                {
                    let l = &e.literals[(i + 1) % e.literals.len()];
                    let literal = l.id.clone();
                    out.push((l.name.clone(), Value::Literal { literal }));
                }
            }
        }
        Value::Choice {
            condition,
            chosen,
            other,
        } => {
            out.push((
                "the two cases exchanged".into(),
                Value::Choice {
                    condition: condition.clone(),
                    chosen: other.clone(),
                    other: chosen.clone(),
                },
            ));
        }
        _ if types.number(v) => {
            if let Value::Binary {
                operator: o @ (Operator::Add | Operator::Sub),
                left,
                right,
            } = v
            {
                let (operator, word) = if *o == Operator::Add {
                    (Operator::Sub, "subtracted")
                } else {
                    (Operator::Add, "added")
                };
                out.push((
                    format!("{word} instead"),
                    Value::Binary {
                        operator,
                        left: left.clone(),
                        right: right.clone(),
                    },
                ));
            }
            let attrs = || model.classes.iter().flat_map(|c| &c.attrs);
            if let Value::Pick { list, largest, .. } = v
                && let Some(r) = attrs()
                    .find(|a| a.id == *list)
                    .and_then(|a| a.range.as_ref())
            {
                // An empty list has the far end of the range.
                let empty = if *largest { r.max } else { r.min };
                out.push((
                    "the other end of the order".into(),
                    Value::Pick {
                        list: list.clone(),
                        largest: !largest,
                        empty,
                    },
                ));
            }
            out.push((
                "one more".into(),
                Value::Binary {
                    operator: Operator::Add,
                    left: Box::new(v.clone()),
                    right: Box::new(Value::Constant { value: 1 }),
                },
            ));
        }
        _ => {}
    }
    out
}

/// What is known of the type of a value: whether it is a number.
struct Types {
    /// Whether each attribute holds, or lists, numbers.
    fields: BTreeMap<String, bool>,
    lists: Capacities,
    names: BTreeMap<String, bool>,
}

impl Types {
    fn of(model: &Model) -> Types {
        let int = |t: &TypeRef| {
            matches!(
                t,
                TypeRef::PrimTypeRef {
                    prim: PrimType::Int
                }
            )
        };
        let attrs = model.classes.iter().flat_map(|c| &c.attrs);
        let events = model
            .classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .flat_map(|m| &m.transitions)
            .flat_map(|t| &t.event.params);
        let operations = model.operations.iter().flat_map(|o| &o.params);
        Types {
            lists: rewrite::capacities(model),
            fields: attrs.map(|a| (a.id.clone(), int(&a.r#type))).collect(),
            names: events
                .chain(operations)
                .map(|p| (p.name.clone(), int(&p.r#type) && p.capacity.is_none()))
                .collect(),
        }
    }

    fn number(&self, v: &Value) -> bool {
        match v {
            // A list given whole to an operation is no number.
            Value::Field { attribute } => {
                self.fields.get(attribute) == Some(&true) && !self.lists.contains_key(attribute)
            }
            Value::Name { name } => self.names.get(name) == Some(&true),
            Value::Constant { .. }
            | Value::Count { .. }
            | Value::Total { .. }
            | Value::Pick { .. }
            | Value::Accumulate { .. }
            | Value::Repeat { .. } => true,
            Value::Item { list, .. } => self.fields.get(list) == Some(&true),
            Value::Unary { operator, .. } => *operator == Operator::Neg,
            Value::Binary { operator, .. } => {
                matches!(operator, Operator::Add | Operator::Sub | Operator::Mul)
            }
            _ => false,
        }
    }
}
