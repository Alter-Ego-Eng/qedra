//! An interpreter of a model's state machines, and conformance tests derived
//! from it (roadmap step 18d, the first rungs of the conformance ladder).
//!
//! The interpreter runs a class as the generated embedded code does: an event
//! whose parameters leave their ranges is `out of range`; otherwise the first
//! transition from the current state whose condition holds fires, with every
//! effect, list update and operation call computed from the values before the
//! event, on a copy; the copy replaces the object only if every range and rule
//! holds (`rule broken` otherwise). No transition from the state is `not
//! allowed`; transitions that all have conditions, none holding, `refused`.
//!
//! [`suite`] derives event sequences from the model: a breadth-first search
//! over the reachable objects with boundary values of every parameter (one
//! below, at and one above each end of its range, and the middle), keeping a
//! sequence whenever it reaches a new (state, event, outcome, transition,
//! values) combination, then seeded random walks. Running each sequence on the
//! model and on an implementation and comparing every step is back-to-back
//! testing: an implementation that differs on any sequence does not conform.

pub mod agreement;
pub mod c;
pub mod equivalence;
pub mod examples;
pub mod faults;
pub mod learn;
pub mod meaning;
pub mod process;
pub mod python;
pub mod rust;
pub mod rust_source;
pub mod scenarios;

use std::collections::BTreeSet;

use qed_cartridge_api::bounded::{self, BoundedClass, Kind};
use qed_cartridge_api::procedure::{self, Branch, Fold, Operator, Procedure, Value};
use qed_cartridge_api::rewrite;
use qed_cartridge_api::targets::{self, Outcome};
use qed_model::ir::{BinaryOp, Expr, ListOp, Model, Operation, PrimType, TypeRef, UnaryOp};

mod execution;
pub mod port;
mod suite;

pub use suite::{Limits, Suite, neighbours, script, suite};
use suite::{combinations, line};

/// A value of an attribute: a whole number, a truth value, the index of an
/// enumeration's literal, or a list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Val {
    Int(i64),
    Bool(bool),
    Enum(usize),
    List(Vec<Val>),
}

/// An object of the class: the index of its state, and its values in the
/// order of the class's attributes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Object {
    pub state: usize,
    pub values: Vec<Val>,
}

/// One event of a test: its index in [`Sim::events`], its arguments
/// (whole numbers; 0 or 1 for a truth value; a literal's index), and what
/// the integrator's functions it calls return, in the order of the calls
/// (`None`: the function refuses). An integrator's function is an input of
/// the test: the model says only what it may return.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Step {
    pub event: usize,
    pub args: Vec<i64>,
    pub results: Vec<Option<i64>>,
}

/// The words of an outcome, as test drivers print them.
pub fn outcome_word(o: Outcome) -> &'static str {
    match o {
        Outcome::Ok => "ok",
        Outcome::InvalidArgument => "invalid_argument",
        Outcome::OutOfRange => "out_of_range",
        Outcome::NotAllowed => "not_allowed",
        Outcome::Refused => "refused",
        Outcome::RuleBroken => "rule_broken",
    }
}

/// The interpreter of one class with a state machine.
pub struct Sim<'a> {
    model: &'a Model,
    class: BoundedClass<'a>,
    /// The queries of the class's lists (step 24).
    queries: Vec<bounded::BoundedQuery<'a>>,
}

/// Values in scope while evaluating: parameters and quantified elements.
type Scope = Vec<(String, Val)>;

impl<'a> Sim<'a> {
    /// The classes of a model that have a state machine, as the embedded
    /// targets see them.
    pub fn classes(model: &'a Model) -> Result<Vec<Sim<'a>>, String> {
        qed_cartridge_api::procedure::refuse_rule_parameters(model).map_err(|e| e.to_string())?;
        let classes = bounded::classes(model, targets::c()).map_err(|e| e.to_string())?;
        let mut queries = bounded::queries(model, targets::c()).map_err(|e| e.to_string())?;
        Ok(classes
            .into_iter()
            .filter(|c| c.machine.is_some())
            .map(|class| {
                let (mine, rest) = queries.drain(..).partition(|q| q.class == class.class.id);
                queries = rest;
                Sim {
                    model,
                    class,
                    queries: mine,
                }
            })
            .collect())
    }

    pub fn name(&self) -> &str {
        &self.class.class.name
    }

    /// The class as the bounded view gives it.
    pub fn class(&self) -> &BoundedClass<'a> {
        &self.class
    }

    /// Whether an expression of the model holds of an object, with no names
    /// in scope: a rule, as the model states it.
    pub fn holds_expr(&self, obj: &Object, e: &Expr) -> Option<bool> {
        match self.eval(obj, &Vec::new(), e)? {
            Val::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The events, in the order of the class's functions: name and the
    /// candidate values of each parameter.
    pub fn events(&self) -> Vec<(String, Vec<Vec<i64>>)> {
        self.class
            .events
            .iter()
            .map(|e| {
                (
                    e.name.clone(),
                    e.kinds.iter().map(|k| self.candidates(k)).collect(),
                )
            })
            .collect()
    }

    /// Boundary values of a parameter's type: around both ends of a range
    /// and its middle, and around every number the model's conditions,
    /// effects, rules and operations compare with; both truth values; every
    /// literal.
    fn candidates(&self, k: &Kind) -> Vec<i64> {
        match k {
            Kind::IntKind { .. } => {
                let r = bounded::range(k).expect("embedded integers have ranges");
                let mut v: Vec<i64> = self
                    .constants()
                    .into_iter()
                    .flat_map(|c| [c - 1, c, c + 1])
                    .filter(|x| r.min <= *x && *x <= r.max)
                    .collect();
                v.extend([
                    r.min - 1,
                    r.min,
                    r.min + 1,
                    r.min + (r.max - r.min) / 2,
                    r.max - 1,
                    r.max,
                    r.max + 1,
                ]);
                v.retain(|x| (i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(x));
                v.sort_unstable();
                v.dedup();
                v
            }
            Kind::BoolKind => vec![0, 1],
            Kind::EnumKind { enumeration } => {
                let n = self
                    .enumeration(enumeration)
                    .map_or(1, |e| e.literals.len());
                (0..n as i64).collect()
            }
        }
    }

    /// The whole numbers written in the class's conditions, effects and
    /// rules, and in the cases of the operations it calls.
    fn constants(&self) -> Vec<i64> {
        let mut out = Vec::new();
        let mut walk = |e: &Expr| collect_ints(e, &mut out);
        for t in &self.machine().transitions {
            t.guard.iter().for_each(&mut walk);
            t.effect.iter().for_each(|a| walk(&a.value));
            t.updates
                .iter()
                .filter_map(|u| u.value.as_ref())
                .for_each(&mut walk);
            for c in &t.calls {
                c.args.iter().for_each(&mut walk);
                if let Some(op) = self.operation(&c.operation) {
                    for case in &op.cases {
                        case.condition.iter().for_each(&mut walk);
                        case.result.iter().for_each(&mut walk);
                    }
                }
            }
        }
        self.class
            .class
            .invariants
            .iter()
            .for_each(|i| walk(&i.expr));
        self.queries
            .iter()
            .filter_map(|q| q.query.condition.as_ref())
            .for_each(&mut walk);
        out.sort_unstable();
        out.dedup();
        out
    }

    fn enumeration(&self, id: &str) -> Option<&'a qed_model::ir::Enum> {
        self.model.enums.iter().find(|e| e.id == id)
    }

    /// The index of an enumeration literal within its enumeration.
    fn literal(&self, id: &str) -> Option<usize> {
        self.model
            .enums
            .iter()
            .find_map(|e| e.literals.iter().position(|l| l.id == id))
    }

    /// The operations the integrator provides (no cases in the model)
    /// that the class calls, by name.
    pub fn externals(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for t in &self.machine().transitions {
            for c in &t.calls {
                if let Some(op) = self.operation(&c.operation)
                    && op.cases.is_empty()
                    && !out.contains(&op.name)
                {
                    out.push(op.name.clone());
                }
            }
        }
        out
    }

    /// The candidate results of the integrator's functions an event calls,
    /// one list per call, in order: around both ends of the result's range
    /// (one outside each end: a broken contract) and its middle; `None`
    /// when the function may refuse.
    fn result_slots(&self, event: usize) -> Vec<Vec<Option<i64>>> {
        let mut slots: Vec<Vec<Option<i64>>> = Vec::new();
        for t in &self.class.events[event].transitions {
            let externals = t
                .calls
                .iter()
                .filter_map(|c| self.operation(&c.operation))
                .filter(|op| op.cases.is_empty());
            for (k, op) in externals.enumerate() {
                let mut v: Vec<Option<i64>> = match (&op.result.r#type, &op.result.range) {
                    (_, Some(r)) => {
                        let mut v: Vec<i64> = self
                            .constants()
                            .into_iter()
                            .flat_map(|c| [c - 1, c, c + 1])
                            .filter(|x| r.min <= *x && *x <= r.max)
                            .collect();
                        v.extend([
                            r.min - 1,
                            r.min,
                            r.min + (r.max - r.min) / 2,
                            r.max,
                            r.max + 1,
                        ]);
                        v.sort_unstable();
                        v.dedup();
                        v.into_iter().map(Some).collect()
                    }
                    (
                        TypeRef::PrimTypeRef {
                            prim: PrimType::Bool,
                        },
                        None,
                    ) => vec![Some(0), Some(1)],
                    (TypeRef::EnumTypeRef { target }, None) => {
                        let n = self.enumeration(target).map_or(1, |e| e.literals.len());
                        (0..n as i64).map(Some).collect()
                    }
                    _ => vec![Some(0)],
                };
                if op.refuses {
                    v.push(None);
                }
                if slots.len() <= k {
                    slots.push(Vec::new());
                }
                for x in v {
                    if !slots[k].contains(&x) {
                        slots[k].push(x);
                    }
                }
            }
        }
        slots
    }

    fn operation(&self, id: &str) -> Option<&'a Operation> {
        self.model.operations.iter().find(|o| o.id == id)
    }

    fn machine(&self) -> &'a qed_model::ir::StateMachine {
        self.class.machine.expect("a class with a machine")
    }

    fn state_index(&self, id: &str) -> usize {
        self.machine()
            .states
            .iter()
            .position(|s| s.id == id)
            .unwrap_or(0)
    }

    /// The name of the state machine.
    pub fn machine_name(&self) -> &str {
        &self.machine().name
    }

    /// The attributes, in order: name, and whether it is a list.
    pub fn values(&self) -> Vec<(String, bool)> {
        self.class
            .values
            .iter()
            .map(|v| (v.attr.name.clone(), v.capacity.is_some()))
            .collect()
    }

    /// Every transition id of the machine.
    pub fn transitions(&self) -> Vec<String> {
        self.machine()
            .transitions
            .iter()
            .map(|t| t.id.clone())
            .collect()
    }

    /// The object after `init`.
    pub fn init(&self) -> (Outcome, Object) {
        let values = self
            .class
            .values
            .iter()
            .map(|v| match (v.capacity, v.initial) {
                (Some(_), _) => Val::List(Vec::new()),
                (None, Some(e)) => self
                    .eval(
                        &Object {
                            state: 0,
                            values: Vec::new(),
                        },
                        &Vec::new(),
                        e,
                    )
                    .unwrap_or(Val::Int(0)),
                (None, None) => Val::Int(0),
            })
            .collect();
        let obj = Object {
            state: self.state_index(&self.machine().initial),
            values,
        };
        if self.rules_hold(&obj) {
            (Outcome::Ok, obj)
        } else {
            (Outcome::RuleBroken, obj)
        }
    }

    /// Run one event: its outcome, the object after it, and the transition
    /// that fired. In debug builds the call is checked against the port's
    /// contract ([`port`]).
    pub fn fire(&self, obj: &Object, step: &Step) -> (Outcome, Object, Option<String>) {
        let fired = self.fire_here(obj, step);
        if cfg!(debug_assertions) {
            self.assert_contract(obj, step, None, &fired);
        }
        fired
    }

    fn fire_here(&self, obj: &Object, step: &Step) -> (Outcome, Object, Option<String>) {
        let e = &self.class.events[step.event];
        for (k, a) in e.kinds.iter().zip(&step.args) {
            if let Some(r) = bounded::range(k)
                && (*a < r.min || *a > r.max)
            {
                return (Outcome::OutOfRange, obj.clone(), None);
            }
        }
        let scope: Scope = e
            .params
            .iter()
            .zip(e.kinds.iter().zip(&step.args))
            .map(|(p, (k, a))| (p.name.clone(), arg(k, *a)))
            .collect();
        let mut guarded = BTreeSet::new();
        let mut unguarded = BTreeSet::new();
        for t in &e.transitions {
            if self.state_index(&t.source) != obj.state {
                continue;
            }
            match &t.guard {
                Some(g) => {
                    guarded.insert(&t.source);
                    if self.eval(obj, &scope, g) != Some(Val::Bool(true)) {
                        continue;
                    }
                }
                None => {
                    unguarded.insert(&t.source);
                }
            }
            let (outcome, next) = self.run(obj, &scope, t, &mut step.results.iter());
            if outcome == Outcome::Ok
                && (!self.rules_hold(&next) || !self.post_holds(obj, &next, &scope, t))
            {
                return (Outcome::RuleBroken, obj.clone(), Some(t.id.clone()));
            }
            let after = if outcome == Outcome::Ok {
                next
            } else {
                obj.clone()
            };
            return (outcome, after, Some(t.id.clone()));
        }
        let refused = !guarded.is_empty() && unguarded.is_empty();
        let o = if refused {
            Outcome::Refused
        } else {
            Outcome::NotAllowed
        };
        (o, obj.clone(), None)
    }

    /// Run one event as its procedure says (`qed_cartridge_api::procedure`),
    /// not as the machine does: the arguments' ranges, the branches in order,
    /// the refused states. Back to back with [`Sim::fire`], this validates the
    /// transformation from the bounded view to procedures. In debug builds
    /// the call is checked against the port's contract ([`port`]).
    pub fn perform(
        &self,
        p: &Procedure,
        obj: &Object,
        step: &Step,
    ) -> (Outcome, Object, Option<String>) {
        let performed = self.perform_here(p, obj, step);
        if cfg!(debug_assertions) {
            self.assert_contract(obj, step, Some(p), &performed);
        }
        performed
    }

    /// [`Sim::perform`] of a procedure with a deliberate fault
    /// ([`faults`]), which breaks the port's contract on purpose: not
    /// checked against it.
    pub fn perform_faulty(
        &self,
        p: &Procedure,
        obj: &Object,
        step: &Step,
    ) -> (Outcome, Object, Option<String>) {
        self.perform_here(p, obj, step)
    }

    fn perform_here(
        &self,
        p: &Procedure,
        obj: &Object,
        step: &Step,
    ) -> (Outcome, Object, Option<String>) {
        let e = &self.class.events[step.event];
        for (a, v) in p.arguments.iter().zip(&step.args) {
            if let Some(r) = &a.range
                && (*v < r.min || *v > r.max)
            {
                return (Outcome::OutOfRange, obj.clone(), None);
            }
        }
        let scope: Scope = e
            .params
            .iter()
            .zip(e.kinds.iter().zip(&step.args))
            .map(|(p, (k, a))| (p.name.clone(), arg(k, *a)))
            .collect();
        for b in &p.branches {
            if self.state_index(&b.source) != obj.state {
                continue;
            }
            if b.guarded
                && b.condition
                    .as_ref()
                    .and_then(|g| self.value(obj, None, &scope, g))
                    != Some(Val::Bool(true))
            {
                continue;
            }
            // What the branch does, as the procedure states it: nothing is
            // read from the model's transition.
            let (outcome, next) = self.execute(obj, &scope, b, &mut step.results.iter());
            let post = b.afterwards.as_ref().is_none_or(|post| {
                self.value(&next, Some(obj), &scope, post) == Some(Val::Bool(true))
            });
            if outcome == Outcome::Ok && (!self.rules_hold(&next) || !post) {
                return (Outcome::RuleBroken, obj.clone(), Some(b.transition.clone()));
            }
            let after = if outcome == Outcome::Ok {
                next
            } else {
                obj.clone()
            };
            return (outcome, after, Some(b.transition.clone()));
        }
        let state = &self.machine().states[obj.state].id;
        let o = if p.refused.contains(state) {
            Outcome::Refused
        } else {
            Outcome::NotAllowed
        };
        (o, obj.clone(), None)
    }

    /// Whether a transition's postcondition (`afterwards …`) holds of the
    /// object after it, reading `the X before the event` from `before`.
    /// The gate proves it; checking it here makes every derived test and
    /// every simulation check it too.
    pub fn post_holds(
        &self,
        before: &Object,
        after: &Object,
        scope: &Scope,
        t: &qed_model::ir::Transition,
    ) -> bool {
        let Some(post) = &t.afterwards else {
            return true;
        };
        let mut scope = scope.clone();
        for v in &self.class.values {
            if let Some(x) = self.index(&v.attr.id).and_then(|i| before.values.get(i)) {
                scope.push((format!("@pre {}", v.attr.id), x.clone()));
            }
        }
        self.eval(after, &scope, post) == Some(Val::Bool(true))
    }

    /// The procedures of this class's events with their lists unrolled
    /// (step 21d), as the hardware target prints them.
    pub fn unrolled(&self) -> Result<Vec<Procedure>, String> {
        let p = procedure::transformed(self.model, targets::c()).map_err(|e| e.to_string())?;
        Ok(rewrite::unrolled(self.model, p)
            .map_err(|e| e.to_string())?
            .machines
            .into_iter()
            .find(|m| m.class == self.class.class.id)
            .map(|m| m.procedures)
            .unwrap_or_default())
    }

    /// Whether a value of procedures holds of an object, with no names in
    /// scope: a rule, as a target prints it.
    pub fn holds(&self, obj: &Object, v: &Value) -> Option<bool> {
        match self.value(obj, None, &Vec::new(), v)? {
            Val::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The procedures of this class's events, as the transformation
    /// written in qed gives them.
    pub fn procedures(&self) -> Result<Vec<Procedure>, String> {
        Ok(procedure::machine(self.model, targets::c(), &self.class)
            .map_err(|e| e.to_string())?
            .map(|m| m.procedures)
            .unwrap_or_default())
    }

    /// The queries of the class, in the order of their functions: name,
    /// the list's attribute name, and the arguments each is called with
    /// after every step (boundary values of its parameters).
    pub fn queries(&self) -> Vec<(String, String, Vec<Vec<i64>>)> {
        self.queries
            .iter()
            .map(|q| {
                let list = self
                    .class
                    .values
                    .iter()
                    .find(|v| v.attr.id == q.list)
                    .map_or(String::new(), |v| v.attr.name.clone());
                let params: Vec<Vec<i64>> = q.kinds.iter().map(|k| self.candidates(k)).collect();
                (q.query.name.clone(), list, combinations(&params, 16))
            })
            .collect()
    }

    /// What a query gives on an object: the elements of its list that meet
    /// its condition, in their order, or the outcome that refuses it.
    pub fn answer(&self, obj: &Object, query: usize, args: &[i64]) -> Result<Vec<Val>, Outcome> {
        let q = &self.queries[query];
        let mut scope: Scope = Vec::new();
        for ((p, k), a) in q.query.params.iter().zip(&q.kinds).zip(args) {
            if let Some(r) = bounded::range(k)
                && !(r.min <= *a && *a <= r.max)
            {
                return Err(Outcome::OutOfRange);
            }
            scope.push((p.name.clone(), arg(k, *a)));
        }
        let i = self
            .class
            .values
            .iter()
            .position(|v| v.attr.id == q.list)
            .expect("the query's list is a value of the class");
        let Val::List(items) = &obj.values[i] else {
            return Ok(Vec::new());
        };
        let element = q.query.element.clone().unwrap_or_default();
        Ok(items
            .iter()
            .filter(|x| match &q.query.condition {
                None => true,
                Some(c) => {
                    let mut sc = scope.clone();
                    sc.push((element.clone(), (*x).clone()));
                    self.eval(obj, &sc, c) == Some(Val::Bool(true))
                }
            })
            .cloned()
            .collect())
    }

    /// The line a test driver prints after an event: the outcome, the
    /// state's index, then every value (a list as `[count v1 v2 ...]`),
    /// then what each query gives for each of its arguments.
    pub fn show(&self, outcome: Outcome, obj: &Object) -> String {
        let mut s = format!("{} {}", outcome_word(outcome), obj.state);
        for v in &obj.values {
            s.push(' ');
            s.push_str(&show_val(v));
        }
        for (k, (_, _, calls)) in self.queries().iter().enumerate() {
            for args in calls {
                s.push_str(" q");
                match self.answer(obj, k, args) {
                    Ok(items) => s.push_str(&show_val(&Val::List(items))),
                    Err(o) => s.push_str(outcome_word(o)),
                }
            }
        }
        s
    }
}

fn collect_ints(e: &Expr, out: &mut Vec<i64>) {
    match e {
        Expr::IntLit { value } => out.push(*value),
        Expr::Unary { op, operand } => {
            if let (UnaryOp::Neg, Expr::IntLit { value }) = (op, &**operand) {
                out.push(-value);
            }
            collect_ints(operand, out);
        }
        Expr::Binary { lhs, rhs, .. } => {
            collect_ints(lhs, out);
            collect_ints(rhs, out);
        }
        Expr::Length { text } => collect_ints(text, out),
        Expr::Contains { text, part } => {
            collect_ints(text, out);
            collect_ints(part, out);
        }
        Expr::Exists { body, .. } | Expr::ForAll { body, .. } => collect_ints(body, out),
        _ => {}
    }
}

fn arg(k: &Kind, a: i64) -> Val {
    match k {
        Kind::IntKind { .. } => Val::Int(a),
        Kind::BoolKind => Val::Bool(a != 0),
        Kind::EnumKind { .. } => Val::Enum(a as usize),
    }
}

fn show_val(v: &Val) -> String {
    match v {
        Val::Int(n) => n.to_string(),
        Val::Bool(b) => u8::from(*b).to_string(),
        Val::Enum(i) => i.to_string(),
        Val::List(items) => {
            let mut s = format!("[{}", items.len());
            for i in items {
                s.push(' ');
                s.push_str(&show_val(i));
            }
            s.push(']');
            s
        }
    }
}

/// The largest (or smallest) of a list of integers, `empty` when it has
/// none: the model's meaning of `the largest of the readings`.
fn extreme(values: Vec<Val>, largest: bool, empty: i64) -> Option<i64> {
    let ints = values
        .into_iter()
        .map(|v| match v {
            Val::Int(i) => Some(i),
            _ => None,
        })
        .collect::<Option<Vec<i64>>>()?;
    Some(if largest {
        ints.into_iter().max().unwrap_or(empty)
    } else {
        ints.into_iter().min().unwrap_or(empty)
    })
}
