//! The `c-embedded` cartridge: C11 for embedded targets, from the domain model
//! alone (no platform model: no database, no network, no heap).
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

use std::cell::RefCell;
use std::collections::BTreeSet;

use qed_cartridge_api::bounded::Range;
use qed_cartridge_api::bounded::{
    self, INT32_MAX, INT32_MIN, Kind, unsupported, uses_param, words as tuml_words, words_num,
};
use qed_cartridge_api::procedure::{
    self, Fold, Invocation, Machine, Operator, Procedure, Value, lower,
};
use qed_cartridge_api::rewrite;
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets::{self, Outcome};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::ir::{Attribute, Class, Model, Parameter, PrimType, StateMachine, TypeRef};

mod header;

mod events;

mod library;

mod expressions;

mod folds;

mod syntax;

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
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let g = Gen::new(input.model)?;
        out.emit(format!("{}.h", g.prefix), g.header()?)?;
        out.emit(format!("{}.c", g.prefix), g.source()?)?;
        Ok(())
    }
}

/// Names a generated function uses for itself: parameters must not hide them.
const LOCALS: &[&str] = &[
    "self", "next", "status", "position", "found", "every", "sum", "result", "gives",
];

/// A name as a C identifier, escaped if it is a reserved word of
/// `model/targets/c.tuml`.
fn c_ident(name: &str) -> String {
    targets::escape(targets::c(), name)
}

fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// ACSL: every field of the object as it was before the call.
fn unchanged(c: &ClassGen<'_>) -> Vec<syntax::C> {
    use syntax::{atom, eq, forall, implies, le, lt, num, paren};
    let old = |x: syntax::C| syntax::C::Old { inner: Box::new(x) };
    let same = |x: String| eq(atom(x.clone()), old(atom(x)));
    let mut out = Vec::new();
    for f in &c.fields {
        match f.capacity {
            Some((n, _)) => {
                out.push(same(format!("self->{}", f.count())));
                out.push(paren(forall(implies(
                    lt(le(num(0), atom("i")), num(n)),
                    same(format!("self->{}[i]", f.ident)),
                ))));
            }
            None => out.push(same(format!("self->{}", f.ident))),
        }
    }
    if c.machine.is_some() {
        out.push(same(format!("self->{}", c.state_field)));
    }
    out
}

/// Whether a C expression calls a function (`name(`), which an ACSL
/// predicate cannot.
fn calls_function(text: &str) -> bool {
    let b = text.as_bytes();
    (1..b.len()).any(|i| b[i] == b'(' && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'))
}

/// An integer literal of C (`INT32_MIN` cannot be written directly).
fn int_lit(v: i64) -> (String, bool) {
    if v == INT32_MIN {
        ("(-2147483647 - 1)".to_string(), true)
    } else if v < 0 {
        (format!("-{}", v.unsigned_abs()), false)
    } else {
        (v.to_string(), true)
    }
}

/// The type that stores a range, and its own bounds: the first type of
/// `model/targets/c.tuml` that holds it. The bounded view keeps ranges within
/// 32 bits, and the target gate proves there is then always one.
fn storage(r: &Range) -> (&'static str, i64, i64) {
    let t = targets::choose(targets::c(), r).expect("the C target holds every 32-bit range");
    (&t.name, t.min, t.max)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CTy {
    Int,
    Bool,
    /// An enumeration, by its model id.
    Enum(String),
}

/// A stored value of a class.
struct Field<'a> {
    attr: &'a Attribute,
    ident: String,
    /// The type of the value, or of each element of a list.
    ty: CTy,
    /// The C type (of each element, for a list).
    c_type: String,
    range: Option<Range>,
    /// The most elements of a list, and the C type of its count.
    capacity: Option<(i64, &'static str)>,
}

impl Field<'_> {
    /// `readings_count`: the field holding how many elements a list holds.
    fn count(&self) -> String {
        format!("{}_count", self.ident)
    }
}

struct EventView<'a> {
    event: bounded::Event<'a>,
    function: String,
}

impl<'a> std::ops::Deref for EventView<'a> {
    type Target = bounded::Event<'a>;
    fn deref(&self) -> &Self::Target {
        &self.event
    }
}

fn cty(k: &Kind) -> CTy {
    match k {
        Kind::IntKind { .. } => CTy::Int,
        Kind::BoolKind => CTy::Bool,
        Kind::EnumKind { enumeration: e } => CTy::Enum(e.clone()),
    }
}

struct ClassGen<'a> {
    class: &'a Class,
    /// `pump`: prefix of the class's type and functions.
    prefix: String,
    fields: Vec<Field<'a>>,
    machine: Option<&'a StateMachine>,
    /// The field holding the state, and the state enumeration's type.
    state_field: String,
    state_type: String,
    events: Vec<EventView<'a>>,
}

struct Gen<'a> {
    model: &'a Model,
    /// `pump`: file names and the status type.
    prefix: String,
    classes: Vec<ClassGen<'a>>,
    /// The operations the model calls: functions the integrator provides.
    bridges: Vec<bounded::Bridge<'a>>,
    /// Static functions (sums, quantifiers) of the class being written, by name.
    helpers: RefCell<Vec<(String, String, qed_model::c::Function)>>,
    /// The elements of the quantifiers being written, innermost last: model
    /// name, C name, type.
    scope: RefCell<Vec<(String, String, CTy)>>,
    /// Whether the ACSL predicate of the class being written states every
    /// rule, so that its events can be proved never to fail their check.
    complete: std::cell::Cell<bool>,
    /// What each event does (`model/transformations/procedures.tuml`).
    machines: Vec<Machine>,
    /// The classes' rules as values, rewritten for C.
    rules: Vec<procedure::Rule>,
    /// The queries on lists, their conditions rewritten for C.
    selections: Vec<procedure::Selection>,
    /// The bodies of the operations defined by cases, rewritten for C.
    computations: Vec<procedure::Computation>,
    /// The queries of the model (step 24).
    queries: Vec<bounded::BoundedQuery<'a>>,
}

impl<'a> Gen<'a> {
    fn new(model: &'a Model) -> Result<Gen<'a>, CartridgeError> {
        let bounded = bounded::classes(model, targets::c())?;
        let mut g = Gen {
            model,
            prefix: snake(&model.name),
            classes: Vec::new(),
            bridges: bounded::bridges(model, targets::c())?,
            helpers: RefCell::new(Vec::new()),
            scope: RefCell::new(Vec::new()),
            complete: std::cell::Cell::new(true),
            machines: Vec::new(),
            rules: Vec::new(),
            selections: Vec::new(),
            computations: Vec::new(),
            queries: bounded::queries(model, targets::c())?,
        };
        let procedures = procedure::procedures(model, targets::c())?;
        g.machines = procedures.machines;
        g.rules = procedures.rules;
        g.selections = procedures.selections;
        g.computations = procedures.computations;
        for b in bounded {
            let cg = g.class(b)?;
            g.classes.push(cg);
        }
        g.check_unique()?;
        Ok(g)
    }

    /// The procedure of an event of a class.
    fn procedure(&self, c: &ClassGen<'_>, e: &EventView<'_>) -> Result<&Procedure, CartridgeError> {
        self.machines
            .iter()
            .find(|m| m.class == c.class.id)
            .and_then(|m| m.procedures.iter().find(|p| p.event == e.name))
            .ok_or_else(|| unsupported(&c.class.id, format!("no procedure for {}", e.name)))
    }

    fn enum_type(&self, id: &str) -> String {
        let e = self.model.enums.iter().find(|e| e.id == id);
        format!("{}_t", snake(e.map_or(id, |e| e.name.as_str())))
    }

    fn enum_literal(&self, id: &str) -> Option<String> {
        let e = self
            .model
            .enums
            .iter()
            .find(|e| e.literals.iter().any(|l| l.id == id))?;
        let l = e.literals.iter().find(|l| l.id == id)?;
        Some(format!("{}_{}", upper(&e.name), upper(&l.name)))
    }

    /// The C type of a value.
    fn c_type(&self, k: &Kind) -> String {
        match k {
            Kind::IntKind { range: r } => storage(r).0.to_string(),
            Kind::BoolKind => "bool".to_string(),
            Kind::EnumKind { enumeration: e } => self.enum_type(e),
        }
    }

    fn class(&self, b: bounded::BoundedClass<'a>) -> Result<ClassGen<'a>, CartridgeError> {
        let c = b.class;
        let prefix = snake(&c.name);
        let mut fields = Vec::new();
        for v in &b.values {
            fields.push(Field {
                attr: v.attr,
                ident: c_ident(&snake(&v.attr.name)),
                ty: cty(&v.kind),
                c_type: self.c_type(&v.kind),
                range: bounded::range(&v.kind).cloned(),
                capacity: v
                    .capacity
                    .map(|n| (n, storage(&Range { min: 0, max: n }).0)),
            });
        }
        let machine = b.machine;
        let (state_field, state_type) = match machine {
            Some(m) => (
                c_ident(&snake(&m.name)),
                format!("{prefix}_{}_t", snake(&m.name)),
            ),
            None => (String::new(), String::new()),
        };
        if machine.is_some() && fields.iter().any(|f| f.ident == state_field) {
            return Err(unsupported(
                &c.id,
                "an attribute has the name of the state machine",
            ));
        }
        let events = b
            .events
            .into_iter()
            .map(|e| EventView {
                function: format!("{prefix}_{}", snake(&e.name)),
                event: e,
            })
            .collect();
        Ok(ClassGen {
            class: c,
            prefix,
            fields,
            machine,
            state_field,
            state_type,
            events,
        })
    }

    /// Every global identifier is generated once.
    fn check_unique(&self) -> Result<(), CartridgeError> {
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
        let upper_prefix = self.prefix.to_ascii_uppercase();
        add(format!("{}_status_t", self.prefix), &self.model.name)?;
        for s in &targets::c().statuses {
            add(format!("{upper_prefix}_{}", s.name), &self.model.name)?;
        }
        for e in &self.model.enums {
            add(self.enum_type(&e.id), &e.id)?;
            for l in &e.literals {
                add(self.enum_literal(&l.id).unwrap_or_default(), &l.id)?;
            }
        }
        for b in &self.bridges {
            add(self.bridge_function(b), &b.op.id)?;
        }
        for c in &self.classes {
            add(format!("{}_t", c.prefix), &c.class.id)?;
            add(format!("{}_init", c.prefix), &c.class.id)?;
            add(format!("{}_rules_hold", c.prefix), &c.class.id)?;
            if let Some(m) = c.machine {
                add(c.state_type.clone(), &m.id)?;
                for st in &m.states {
                    add(c.state_literal(&st.id), &st.id)?;
                }
                for e in &c.events {
                    add(e.function.clone(), &e.transitions[0].id)?;
                }
            }
        }
        Ok(())
    }

    fn status_type(&self) -> String {
        format!("{}_status_t", self.prefix)
    }

    /// The status code of an outcome, named in `model/targets/c.tuml`.
    fn status(&self, o: Outcome) -> String {
        format!(
            "{}_{}",
            self.prefix.to_ascii_uppercase(),
            targets::status(targets::c(), o).name
        )
    }

    // ---- source ------------------------------------------------------------

    /// The source: the transformation `model/transformations/c-embedded.tuml`
    /// makes its banner, includes and each class's `init` (step 54d, slice
    /// 5b); the other functions are added here, in their places.
    fn source(&self) -> Result<String, CartridgeError> {
        let made = self.made(Some("source"))?;
        let mut made_items = made.items.into_iter().peekable();
        let mut items: Vec<syntax::TopLevel> = made_items.by_ref().take(1).collect();
        // The transformation writes the library functions when every one
        // called reads only integers, truths and enumerations.
        let library: Vec<&bounded::Bridge<'_>> = self
            .bridges
            .iter()
            .filter(|b| !b.op.cases.is_empty() && bounded::is_called(self.model, &b.op.id))
            .collect();
        let made_library = library.iter().all(|b| {
            b.op.params.iter().all(|p| p.capacity.is_none())
                && self
                    .computations
                    .iter()
                    .filter(|c| c.operation == b.op.id)
                    .flat_map(|c| &c.cases)
                    .flat_map(|a| a.condition.iter().chain(a.result.iter()))
                    .all(|v| !procedure::any(v, &|x| !scalar(x)))
        });
        for b in library {
            if made_library {
                items.extend(made_items.by_ref().take(1));
            } else {
                items.push(self.library_function(b)?);
            }
        }
        for c in &self.classes {
            // The transformation writes the predicate and `rules_hold` of a
            // class whose rules read no list in a loop.
            let mut body = if self.plain(c) {
                // The helpers its rules call come first: they join the
                // class's helpers, which the events' may reuse.
                while let Some(syntax::TopLevel::Definition { function, .. }) = made_items.peek()
                    && function.r#static
                {
                    let Some(syntax::TopLevel::Definition { function, .. }) = made_items.next()
                    else {
                        unreachable!()
                    };
                    let text = syntax::print_function(&function)?;
                    self.helpers
                        .borrow_mut()
                        .push((function.name.clone(), text, function));
                }
                self.complete.set(self.stated(c));
                made_items.by_ref().take(2).collect()
            } else {
                self.rules_hold(c)?
            };
            // An integrator's function is trusted by no proof: its result is
            // checked at run time, so that check may fail.
            let external = self
                .machines
                .iter()
                .filter(|m| m.class == c.class.id)
                .flat_map(|m| m.procedures.iter().flat_map(|p| p.branches.iter()))
                .any(|b| {
                    b.calls.iter().any(|call| {
                        self.bridges
                            .iter()
                            .any(|o| o.op.id == call.operation && o.op.cases.is_empty())
                    })
                });
            if external {
                self.complete.set(false);
            }
            body.extend(made_items.by_ref().take(1));
            // The transformation writes the events of such a class when
            // none calls an operation, sums over a list, computes a value in
            // rounds or has a loop inside another: all of them or none, so
            // that their helper functions come in their order.
            let made_events = self.plain(c)
                && c.events
                    .iter()
                    .map(|e| self.procedure(c, e).map(simple))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .all(|x| x);
            for e in &c.events {
                if made_events {
                    body.extend(made_items.by_ref().take(1));
                } else {
                    body.push(self.event(c, e, self.procedure(c, e)?)?);
                }
            }
            // The transformation writes the queries of such a class when
            // no condition sums over a list, computes a value in rounds or
            // has a loop inside another.
            let made_queries = made_events
                && self
                    .selections
                    .iter()
                    .filter(|s| s.class == c.class.id)
                    .all(|s| {
                        !s.condition.as_ref().is_some_and(|v| {
                            procedure::any(v, &|x| match x {
                                Value::Accumulate { .. } | Value::Repeat { .. } => true,
                                Value::Loop {
                                    condition: Some(inner),
                                    ..
                                } => procedure::any(inner, &folds),
                                _ => false,
                            })
                        })
                    });
            for q in self.queries.iter().filter(|q| q.class == c.class.id) {
                if made_queries {
                    body.extend(made_items.by_ref().take(1));
                } else {
                    body.push(self.query(c, q)?);
                }
            }
            // Static functions first: C needs them declared before use.
            for (_, _, helper) in self.helpers.borrow_mut().drain(..) {
                items.push(syntax::definition(helper));
            }
            items.extend(body);
        }
        syntax::print_file(&syntax::File { items, ..made })
    }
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

/// A loop over a list, a sum or a value computed in rounds.
fn folds(x: &Value) -> bool {
    matches!(
        x,
        Value::Loop { .. } | Value::Accumulate { .. } | Value::Repeat { .. }
    )
}

/// Whether `model/transformations/c-embedded.tuml` writes an event (its
/// `simple`): no branch has a loop inside another, and no postcondition restates a sum or rounds of an earlier branch's
/// condition (whose helper function names the later transition).
fn simple(p: &Procedure) -> bool {
    let fold = |x: &Value| {
        matches!(
            x,
            Value::Loop { .. } | Value::Accumulate { .. } | Value::Repeat { .. }
        )
    };
    let nested = |x: &Value| match x {
        Value::Loop {
            condition: Some(inner),
            ..
        } => procedure::any(inner, &fold),
        Value::Accumulate { value, .. } => procedure::any(value, &fold),
        Value::Repeat {
            start, step, stop, ..
        } => [start, step, stop].iter().any(|x| procedure::any(x, &fold)),
        _ => false,
    };
    let rounds = |x: &Value| matches!(x, Value::Accumulate { .. } | Value::Repeat { .. });
    p.branches.iter().enumerate().all(|(k, b)| {
        let tested = b.afterwards.as_ref().is_some_and(|post| {
            let lists = |x: &Value| procedure::reads_lists(x);
            !(lists(post)
                || b.condition.as_ref().is_some_and(lists)
                || p.branches[..k]
                    .iter()
                    .filter(|o| o.source == b.source)
                    .any(|o| o.condition.as_ref().is_some_and(lists)))
        });
        b.condition
            .iter()
            .chain(b.writes.iter().map(|w| &w.value))
            .chain(b.updates.iter().filter_map(|u| u.value.as_ref()))
            .chain(b.calls.iter().flat_map(|c| c.arguments.iter()))
            .chain(b.afterwards.iter())
            .all(|v| !procedure::any(v, &nested))
            && !(tested
                && p.branches[..k]
                    .iter()
                    .filter(|o| o.source == b.source)
                    .any(|o| {
                        o.condition
                            .as_ref()
                            .is_some_and(|g| procedure::any(g, &rounds))
                    }))
    })
}

impl Gen<'_> {
    /// Whether `model/transformations/c-embedded.tuml` writes the rules of
    /// a class (its `plain`): no loop (a quantifier, a sum, a value
    /// computed in rounds) inside another.
    fn plain(&self, c: &ClassGen<'_>) -> bool {
        let fold = |x: &Value| {
            matches!(
                x,
                Value::Loop { .. } | Value::Accumulate { .. } | Value::Repeat { .. }
            )
        };
        self.rules
            .iter()
            .filter(|r| r.class == c.class.id)
            .all(|r| {
                !procedure::any(&r.value, &|v| match v {
                    Value::Loop {
                        condition: Some(inner),
                        ..
                    } => procedure::any(inner, &fold),
                    Value::Accumulate { value, .. } => procedure::any(value, &fold),
                    Value::Repeat {
                        start, step, stop, ..
                    } => [start, step, stop].iter().any(|x| procedure::any(x, &fold)),
                    _ => false,
                })
            })
    }

    /// Whether the ACSL predicate of a class states every rule: none
    /// reads a list in a loop, which calls a function (its `stated`).
    fn stated(&self, c: &ClassGen<'_>) -> bool {
        self.rules
            .iter()
            .filter(|r| r.class == c.class.id)
            .all(|r| {
                !procedure::any(&r.value, &|v| {
                    matches!(
                        v,
                        Value::Loop { .. } | Value::Accumulate { .. } | Value::Repeat { .. }
                    )
                })
            })
    }
}

/// The list a sum or quantifier reads.
fn list_field<'c, 'a>(
    c: &'c ClassGen<'a>,
    element: &str,
    id: &str,
) -> Result<&'c Field<'a>, CartridgeError> {
    c.fields
        .iter()
        .find(|f| f.attr.id == id && f.capacity.is_some())
        .ok_or_else(|| unsupported(element, format!("{id} is not a stored list")))
}

/// The object as a pointer: `self->` gives `self`, `next.` gives `&next`.
fn pointer(obj: &str) -> String {
    match obj.strip_suffix("->") {
        Some(p) => p.to_string(),
        None => format!("&{}", obj.trim_end_matches('.')),
    }
}

/// An integer literal stored in a field (`0U` for unsigned types).
fn literal(f: &Field<'_>, value: i64) -> String {
    if f.c_type.starts_with('u') {
        format!("{value}U")
    } else {
        int_lit(value).0
    }
}

impl ClassGen<'_> {
    fn state_name<'s>(&'s self, id: &'s str) -> &'s str {
        self.machine
            .and_then(|m| m.states.iter().find(|st| st.id == id))
            .map_or(id, |st| st.name.as_str())
    }

    fn state_literal(&self, id: &str) -> String {
        let m = self.machine.unwrap();
        let name = m
            .states
            .iter()
            .find(|st| st.id == id)
            .map_or(id, |st| st.name.as_str());
        format!(
            "{}_{}_{}",
            self.prefix.to_ascii_uppercase(),
            upper(&m.name),
            upper(name)
        )
    }
}
