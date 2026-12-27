//! The meaning of an event as SMT-LIB, written directly from the procedure
//! model (roadmap step 62c): from any object the model allows and any
//! arguments, the answer, the object after, and what each query gives. It
//! is what the generated C and the generated SystemVerilog are proved to do
//! ([`crate::agreement`]), and what two versions of the procedures are
//! compared by ([`crate::equivalence`]).
//!
//! It is written by hand, not by a transformation and a printing grammar as
//! the targets are, on purpose: a judge must not share the machine of what
//! it judges. A fault of the transformation engine or of the grammar printer
//! would otherwise be in the code and in its meaning alike. What it shares
//! with the targets is what comes before their rewrites: the parser, the
//! bounded view and the transformation to procedures. The interpreter of
//! procedures keeps it honest: `tests/meaning.rs` runs the two back to back.
//!
//! The same text is written over the whole numbers, which cannot overflow,
//! and over numbers of 32 bits, in which the generated code calculates.
//! [`Script::overflows`] lists when a calculation leaves them: that none
//! does, which the solver is asked too, makes the two mean the same. What
//! comes in and goes out, the numbers of an object and the arguments, has
//! 64 bits then, wide enough for every type of the code, so that nothing is
//! lost before it is compared.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use qed_cartridge_api::bounded::{self, BoundedClass, Kind};
use qed_cartridge_api::procedure::{Branch, Operator, Procedure, Procedures, Rule, Value};
use qed_cartridge_api::rust::snake;
use qed_model::ir::{Expr, Model, Operation, PrimType, Query, TypeRef, UnaryOp};

/// How a number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbers {
    /// The whole numbers: `Int`.
    Whole,
    /// Two's complement: 32 bits, and 64 for what comes in and goes out.
    Bits,
}

impl Numbers {
    pub fn sort(self) -> &'static str {
        match self {
            Numbers::Whole => "Int",
            Numbers::Bits => "(_ BitVec 32)",
        }
    }

    /// The sort of a number that comes in or goes out.
    pub fn wide_sort(self) -> &'static str {
        match self {
            Numbers::Whole => "Int",
            Numbers::Bits => "(_ BitVec 64)",
        }
    }

    /// A number as it comes in or goes out.
    pub fn wide(self, n: i64) -> String {
        match self {
            Numbers::Whole => self.number(n),
            // A negative number is written as the bits that hold it.
            Numbers::Bits => format!("(_ bv{} 64)", n.cast_unsigned()),
        }
    }

    /// A calculated number, going out.
    pub fn widened(self, x: &str) -> String {
        match self {
            Numbers::Whole => x.to_string(),
            Numbers::Bits => format!("((_ sign_extend 32) {x})"),
        }
    }

    /// A number that comes in, to calculate with: the same if it is within
    /// 32 bits ([`Numbers::fits`]).
    fn narrowed(self, x: &str) -> String {
        match self {
            Numbers::Whole => x.to_string(),
            Numbers::Bits => format!("((_ extract 31 0) {x})"),
        }
    }

    /// Whether a number that comes in is within 32 bits, signed.
    fn fits(self, x: &str) -> String {
        match self {
            Numbers::Whole => "true".into(),
            Numbers::Bits => format!("(= {x} {})", self.widened(&self.narrowed(x))),
        }
    }

    pub fn number(self, n: i64) -> String {
        match (self, n < 0) {
            (Numbers::Whole, false) => n.to_string(),
            (Numbers::Whole, true) => format!("(- {})", n.unsigned_abs()),
            // The low 32 bits: `Meaning::term` refuses a number that needs more.
            (Numbers::Bits, _) => format!("(_ bv{} 32)", n.cast_unsigned() & 0xffff_ffff),
        }
    }

    fn less(self, x: &str, y: &str) -> String {
        match self {
            Numbers::Whole => format!("(< {x} {y})"),
            Numbers::Bits => format!("(bvslt {x} {y})"),
        }
    }

    fn at_most(self, x: &str, y: &str) -> String {
        match self {
            Numbers::Whole => format!("(<= {x} {y})"),
            Numbers::Bits => format!("(bvsle {x} {y})"),
        }
    }

    /// Whether a number that comes in is one of the first `n`.
    fn among(self, x: &str, n: i64) -> String {
        let low = self.at_most(&self.wide(0), x);
        format!("(and {low} {})", self.less(x, &self.wide(n)))
    }

    pub fn between(self, x: &str, min: i64, max: i64) -> String {
        let low = self.at_most(&self.number(min), x);
        format!("(and {low} {})", self.at_most(x, &self.number(max)))
    }
}

/// A script being written.
pub struct Script {
    pub numbers: Numbers,
    pub text: String,
    fresh: usize,
    used: BTreeSet<String>,
    /// Over 32 bits: when a calculation of the script leaves them. None can
    /// be true if the script is to mean what it means over whole numbers.
    pub overflows: Vec<String>,
    /// When what is being written matters: a branch that is not taken may
    /// calculate anything.
    when: String,
}

impl Script {
    pub fn new(numbers: Numbers) -> Script {
        Script {
            numbers,
            text: String::new(),
            fresh: 0,
            used: BTreeSet::new(),
            overflows: Vec::new(),
            when: "true".into(),
        }
    }

    pub fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
    }

    pub fn note(&mut self, text: &str) {
        self.line(&format!("; {}", text.replace('\n', " ")));
    }

    /// A name for a term, so that no term is written twice.
    fn named(&mut self, sort: &str, term: &str) -> String {
        self.fresh += 1;
        let name = format!("t{}", self.fresh);
        let _ = writeln!(self.text, "(define-fun {name} () {sort} {term})");
        name
    }

    fn number_named(&mut self, term: &str) -> String {
        self.named(self.numbers.sort(), term)
    }

    fn truth_named(&mut self, term: &str) -> String {
        self.named("Bool", term)
    }

    /// A constant nothing is known of.
    fn unknown(&mut self, name: &str) -> String {
        let mut name = name.to_string();
        while !self.used.insert(name.clone()) {
            name.push('_');
        }
        let sort = self.numbers.wide_sort();
        self.line(&format!("(declare-const {name} {sort})"));
        name
    }

    fn calculated(&mut self, o: &Operator, x: &str, y: &str) -> String {
        let (whole, bits, leaves) = match o {
            Operator::Add => ("+", "bvadd", "bvsaddo"),
            Operator::Mul => ("*", "bvmul", "bvsmulo"),
            _ => ("-", "bvsub", "bvssubo"),
        };
        match self.numbers {
            Numbers::Whole => format!("({whole} {x} {y})"),
            Numbers::Bits => {
                let when = &self.when;
                self.overflows
                    .push(format!("(and {when} ({leaves} {x} {y}))"));
                format!("({bits} {x} {y})")
            }
        }
    }

    /// The sum of terms, one after the other.
    fn sum(&mut self, terms: &[String]) -> String {
        let mut total = self.numbers.number(0);
        for x in terms {
            let next = self.calculated(&Operator::Add, &total, x);
            total = self.number_named(&next);
        }
        total
    }
}

/// An attribute as terms: its value, or a list's count and elements.
#[derive(Debug, Clone)]
pub enum Held {
    One(String),
    List(String, Vec<String>),
}

pub type Fields = BTreeMap<String, Held>;
/// The names in scope, each with its term.
pub type Names = Vec<(String, String)>;

/// One of the numbers an object is made of, in a fixed order: the state,
/// then each attribute, a list as its count and its elements.
#[derive(Debug, Clone)]
pub struct Part {
    /// What a reader calls it: `rate`, `readings_count`, `readings[3]`.
    pub label: String,
    pub term: String,
    /// The count and the position, for an element of a list, which means
    /// something only while the count is above the position.
    pub held: Option<(String, usize)>,
}

/// An object nothing is known of.
pub struct Object {
    /// The constants its numbers are.
    pub raw: Vec<Part>,
    /// What the model sees: an element the list does not hold reads as 0, so
    /// that nothing can depend on it.
    pub fields: Fields,
    /// Whether the state, each truth value and each value of an enumeration
    /// is one.
    pub declared: String,
    /// Whether every number is within 32 bits: those of an object the model
    /// allows are.
    pub fits: String,
}

/// What a query gives.
pub struct Given {
    /// Whether an argument is outside its range: then it gives nothing.
    pub outside: String,
    /// For each position of the list, whether its element is given.
    pub positions: Vec<String>,
}

/// What an event does.
pub struct Effect {
    /// One of [`OK`] to [`RULE_BROKEN`].
    pub answer: String,
    pub after: Fields,
    /// For each branch: its transition, and whether it is taken and kept.
    pub taken: Vec<(String, String)>,
}

/// The answers of an event, numbered.
pub const OK: i64 = 0;
pub const OUT_OF_RANGE: i64 = 1;
pub const NOT_ALLOWED: i64 = 2;
pub const REFUSED: i64 = 3;
pub const RULE_BROKEN: i64 = 4;

/// The state, held like an attribute.
const STATE: &str = "";

/// The name of an integrator's function in a formula: CBMC writes a call of
/// a C function with this prefix as a function nothing is known of, but that
/// equal arguments give equal results.
pub const UNKNOWN: &str = "__CPROVER_uninterpreted_";

pub fn all(parts: &[String]) -> String {
    match parts {
        [] => "true".into(),
        [one] => one.clone(),
        _ => format!("(and {})", parts.join(" ")),
    }
}

pub fn any(parts: &[String]) -> String {
    match parts {
        [] => "false".into(),
        [one] => one.clone(),
        _ => format!("(or {})", parts.join(" ")),
    }
}

/// The class of a model whose events are written.
pub struct Meaning<'a> {
    pub model: &'a Model,
    pub class: &'a BoundedClass<'a>,
    pub procedures: &'a Procedures,
}

impl Meaning<'_> {
    pub fn procedure(&self, e: usize) -> Option<&Procedure> {
        let mut machines = self.procedures.machines.iter();
        let machine = machines.find(|m| m.class == self.class.class.id)?;
        let name = &self.class.events[e].name;
        machine.procedures.iter().find(|p| p.event == *name)
    }

    pub fn rules(&self) -> Vec<&Rule> {
        let mine = |r: &&Rule| r.class == self.class.class.id;
        self.procedures.rules.iter().filter(mine).collect()
    }

    fn state(&self, id: &str) -> Result<i64, String> {
        let m = self.class.machine.ok_or("no state machine")?;
        let i = m.states.iter().position(|s| s.id == id);
        i.map(|i| i as i64).ok_or_else(|| format!("no state {id}"))
    }

    fn literal(&self, id: &str) -> Result<i64, String> {
        let mut enums = self.model.enums.iter();
        let found = enums.find_map(|e| e.literals.iter().position(|l| l.id == id));
        found.map(|i| i as i64).ok_or("no such value".into())
    }

    /// How many values a kind other than a number has.
    fn values(&self, k: &Kind) -> Option<i64> {
        match k {
            Kind::IntKind { .. } => None,
            Kind::BoolKind => Some(2),
            Kind::EnumKind { enumeration } => {
                let e = self.model.enums.iter().find(|e| e.id == *enumeration);
                Some(e.map_or(1, |e| e.literals.len()) as i64)
            }
        }
    }

    /// An object whose numbers are constants nothing is known of.
    pub fn object(&self, s: &mut Script) -> Object {
        let numbers = s.numbers;
        let mut raw = Vec::new();
        let mut fields = Fields::new();
        let (mut declared, mut fits) = (Vec::new(), Vec::new());
        s.note("the object before");
        let state = s.unknown("before.state");
        let low = numbers.narrowed(&state);
        if let Some(m) = self.class.machine {
            declared.push(numbers.among(&state, m.states.len() as i64));
        }
        raw.push(Part {
            label: "state".into(),
            term: state,
            held: None,
        });
        fields.insert(STATE.into(), Held::One(low));
        for v in &self.class.values {
            let name = snake(&v.attr.name);
            let among = self.values(&v.kind);
            let bool = v.kind == Kind::BoolKind;
            let Some(n) = v.capacity else {
                let x = s.unknown(&format!("before.{name}"));
                match among {
                    Some(n) => declared.push(numbers.among(&x, n)),
                    None => fits.push(numbers.fits(&x)),
                }
                let low = numbers.narrowed(&x);
                let value = if bool { truth(numbers, &low) } else { low };
                fields.insert(v.attr.id.clone(), Held::One(value));
                raw.push(Part {
                    label: name,
                    term: x,
                    held: None,
                });
                continue;
            };
            let wide = s.unknown(&format!("before.{name}.count"));
            let count = s.number_named(&numbers.narrowed(&wide));
            fits.push(numbers.fits(&wide));
            raw.push(Part {
                label: format!("{name}_count"),
                term: wide,
                held: None,
            });
            let mut items = Vec::new();
            for i in 0..n as usize {
                let x = s.unknown(&format!("before.{name}.{i}"));
                let here = numbers.less(&numbers.number(i as i64), &count);
                match among {
                    Some(n) => {
                        let one = numbers.among(&x, n);
                        declared.push(format!("(or (not {here}) {one})"));
                    }
                    None => fits.push(format!("(or (not {here}) {})", numbers.fits(&x))),
                }
                let low = numbers.narrowed(&x);
                items.push(if bool {
                    s.truth_named(&format!("(and {here} {})", truth(numbers, &low)))
                } else {
                    s.number_named(&format!("(ite {here} {low} {})", numbers.number(0)))
                });
                raw.push(Part {
                    label: format!("{name}[{i}]"),
                    term: x,
                    held: Some((count.clone(), i)),
                });
            }
            fields.insert(v.attr.id.clone(), Held::List(count, items));
        }
        let declared = s.truth_named(&all(&declared));
        let fits = s.truth_named(&all(&fits));
        Object {
            raw,
            fields,
            declared,
            fits,
        }
    }

    /// The numbers of an object, in the order of [`Object::raw`].
    pub fn parts(&self, numbers: Numbers, fields: &Fields) -> Vec<Part> {
        let number = |k: &Kind, x: &String| match k {
            Kind::BoolKind => from_truth(numbers, x),
            _ => x.clone(),
        };
        let mut out = Vec::new();
        if let Some(Held::One(x)) = fields.get(STATE) {
            out.push(Part {
                label: "state".into(),
                term: x.clone(),
                held: None,
            });
        }
        for v in &self.class.values {
            let name = snake(&v.attr.name);
            match fields.get(&v.attr.id) {
                Some(Held::One(x)) => out.push(Part {
                    label: name,
                    term: number(&v.kind, x),
                    held: None,
                }),
                Some(Held::List(count, items)) => {
                    out.push(Part {
                        label: format!("{name}_count"),
                        term: count.clone(),
                        held: None,
                    });
                    for (i, x) in items.iter().enumerate() {
                        out.push(Part {
                            label: format!("{name}[{i}]"),
                            term: number(&v.kind, x),
                            held: Some((count.clone(), i)),
                        });
                    }
                }
                None => {}
            }
        }
        out
    }

    /// Whether the numbers of an object are `theirs`, going out, in the same
    /// order: an element the list does not hold may be anything.
    pub fn same(&self, numbers: Numbers, fields: &Fields, theirs: &[String]) -> String {
        let parts = self.parts(numbers, fields);
        if parts.len() != theirs.len() {
            return "false".into();
        }
        let each = parts.iter().zip(theirs).map(|(p, x)| {
            let same = format!("(= {} {x})", numbers.widened(&p.term));
            match &p.held {
                None => same,
                Some((n, i)) => format!(
                    "(or (not {}) {same})",
                    numbers.less(&numbers.number(*i as i64), n)
                ),
            }
        });
        all(&each.collect::<Vec<_>>())
    }

    /// The object after a reset: the initial state and values, lists empty.
    pub fn initial(&self, numbers: Numbers) -> Result<Fields, String> {
        let machine = self.class.machine.ok_or("no state machine")?;
        let mut fields = Fields::new();
        let state = numbers.number(self.state(&machine.initial)?);
        fields.insert(STATE.into(), Held::One(state));
        for v in &self.class.values {
            let none = if v.kind == Kind::BoolKind {
                "false".to_string()
            } else {
                numbers.number(0)
            };
            let held = match (v.capacity, v.initial) {
                (Some(n), _) => Held::List(numbers.number(0), vec![none; n as usize]),
                (None, Some(e)) => Held::One(self.constant(numbers, e)?),
                (None, None) => return Err(format!("no initial value for {}", v.attr.id)),
            };
            fields.insert(v.attr.id.clone(), held);
        }
        Ok(fields)
    }

    fn constant(&self, numbers: Numbers, e: &Expr) -> Result<String, String> {
        let negative = |e: &Expr| match e {
            Expr::IntLit { value } => Some(-value),
            _ => None,
        };
        match e {
            Expr::BoolLit { value } => Ok(value.to_string()),
            Expr::IntLit { value } => Ok(numbers.number(*value)),
            Expr::EnumLit { literal } => Ok(numbers.number(self.literal(literal)?)),
            Expr::Unary {
                op: UnaryOp::Neg,
                operand,
            } if negative(operand).is_some() => {
                Ok(numbers.number(negative(operand).unwrap_or_default()))
            }
            other => Err(format!("not an initial value: {other:?}")),
        }
    }

    /// The arguments of an event: 32-bit numbers, and declared values where
    /// they are truth values or values of an enumeration. Also the constants
    /// they are, in order, and that they are such.
    pub fn arguments(&self, s: &mut Script, e: usize) -> (Names, Vec<String>, String) {
        let event = &self.class.events[e];
        let kinds: Vec<_> = event
            .params
            .iter()
            .zip(event.kinds.iter().cloned())
            .collect();
        let kinds = kinds.into_iter().map(|(p, k)| (p.name.clone(), k));
        self.given(s, kinds.collect())
    }

    fn given(&self, s: &mut Script, kinds: Vec<(String, Kind)>) -> (Names, Vec<String>, String) {
        let (mut names, mut raw, mut declared) = (Names::new(), Vec::new(), Vec::new());
        if !kinds.is_empty() {
            s.note("the arguments");
        }
        for (name, kind) in kinds {
            let x = s.unknown(&format!("given.{}", snake(&name)));
            declared.push(match self.values(&kind) {
                Some(n) => s.numbers.among(&x, n),
                None => s.numbers.fits(&x),
            });
            let low = s.numbers.narrowed(&x);
            let value = match kind {
                Kind::BoolKind => truth(s.numbers, &low),
                _ => low,
            };
            names.push((name, value));
            raw.push(x);
        }
        let declared = s.truth_named(&all(&declared));
        (names, raw, declared)
    }

    /// Whether the state and the values are declared ones, the ranges hold
    /// and the rules hold: what the model allows.
    pub fn keeps(&self, s: &mut Script, object: &Fields) -> Result<String, String> {
        let mut parts = vec![self.within(s, object)?];
        for r in self.rules() {
            parts.push(self.term(s, object, &Names::new(), &r.value)?);
        }
        Ok(s.truth_named(&all(&parts)))
    }

    /// Whether the state and the values are declared ones and the ranges
    /// hold.
    pub fn within(&self, s: &mut Script, object: &Fields) -> Result<String, String> {
        let numbers = s.numbers;
        let mut parts = Vec::new();
        if let (Some(m), Some(Held::One(state))) = (self.class.machine, object.get(STATE)) {
            parts.push(numbers.between(state, 0, m.states.len() as i64 - 1));
        }
        for v in &self.class.values {
            let range = |x: &str| match (&v.kind, self.values(&v.kind)) {
                (Kind::BoolKind, _) => None,
                (_, Some(n)) => Some(numbers.between(x, 0, n - 1)),
                (k, None) => bounded::range(k).map(|r| numbers.between(x, r.min, r.max)),
            };
            match object.get(&v.attr.id) {
                Some(Held::One(x)) => parts.extend(range(x)),
                Some(Held::List(n, items)) => {
                    parts.push(numbers.between(n, 0, items.len() as i64));
                    for (i, x) in items.iter().enumerate() {
                        let here = numbers.less(&numbers.number(i as i64), n);
                        parts.extend(range(x).map(|r| format!("(or (not {here}) {r})")));
                    }
                }
                None => return Err(format!("no value for {}", v.attr.id)),
            }
        }
        Ok(s.truth_named(&all(&parts)))
    }

    /// The functions the integrator provides: what each gives, and whether
    /// it refuses. Every argument is a number, a list its count and as many
    /// elements as the function can take.
    pub fn externals(&self, s: &mut Script) {
        for op in self.model.operations.iter().filter(|o| o.cases.is_empty()) {
            let many: i64 = op
                .params
                .iter()
                .map(|p| p.capacity.map_or(1, |n| n + 1))
                .sum();
            let sorts = vec![s.numbers.wide_sort(); many as usize].join(" ");
            let result = s.numbers.sort();
            let name = snake(&op.name);
            s.note(&format!("the integrator's function `{name}`"));
            s.line(&format!("(declare-fun {UNKNOWN}{name} ({sorts}) {result})"));
            s.line(&format!(
                "(declare-fun {UNKNOWN}{name}_refuses ({sorts}) {result})"
            ));
        }
    }

    /// What an event does to an object.
    pub fn event(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        e: usize,
    ) -> Result<Effect, String> {
        let numbers = s.numbers;
        let p = self.procedure(e).ok_or("an event without a procedure")?;
        let Some(Held::One(state)) = before.get(STATE) else {
            return Err("no state".into());
        };
        let state = state.clone();
        s.note(&format!("the event `{}`", p.event));
        let mut outside = Vec::new();
        for a in &p.arguments {
            if let (Some(r), Some((_, x))) = (&a.range, names.iter().find(|(n, _)| *n == a.name)) {
                outside.push(format!("(not {})", numbers.between(x, r.min, r.max)));
            }
        }
        // Whether each branch is the one taken, its answer and its object.
        let mut taken = Vec::new();
        let mut free: Vec<String> = outside.iter().map(|o| format!("(not {o})")).collect();
        for b in &p.branches {
            s.note(&b.transition);
            let source = numbers.number(self.state(&b.source)?);
            let mut when = free.clone();
            when.push(format!("(= {state} {source})"));
            s.when = all(&when);
            if let Some(c) = b.condition.as_ref().filter(|_| b.guarded) {
                when.push(self.term(s, before, names, c)?);
            }
            let when = s.truth_named(&all(&when));
            free.push(format!("(not {when})"));
            s.when.clone_from(&when);
            let (answer, after) = self.branch(s, before, names, b)?;
            s.when = "true".into();
            taken.push((b.transition.clone(), when, answer, after));
        }
        s.note("the answer, then the object after");
        let mut answer = numbers.number(NOT_ALLOWED);
        for r in &p.refused {
            let source = numbers.number(self.state(r)?);
            let refused = numbers.number(REFUSED);
            answer = format!("(ite (= {state} {source}) {refused} {answer})");
        }
        for (_, when, a, _) in taken.iter().rev() {
            answer = format!("(ite {when} {a} {answer})");
        }
        for o in &outside {
            answer = format!("(ite {o} {} {answer})", numbers.number(OUT_OF_RANGE));
        }
        let answer = s.number_named(&answer);
        let mut after = before.clone();
        let mut kept = Vec::new();
        for (id, when, a, object) in &taken {
            let when = s.truth_named(&format!("(and {when} (= {a} {}))", numbers.number(OK)));
            kept.push((id.clone(), when.clone()));
            for (id, held) in &mut after {
                let pick = |x: &mut String, y: &String| {
                    if x != y {
                        *x = format!("(ite {when} {y} {x})");
                    }
                };
                match (held, &object[id]) {
                    (Held::One(x), Held::One(y)) => pick(x, y),
                    (Held::List(n, x), Held::List(m, y)) => {
                        pick(n, m);
                        x.iter_mut().zip(y).for_each(|(x, y)| pick(x, y));
                    }
                    _ => return Err("a value that is a list or not".into()),
                }
            }
        }
        Ok(Effect {
            answer,
            after,
            taken: kept,
        })
    }

    /// What a branch does once taken: its answer and its object. Every value
    /// reads the object before the event.
    fn branch(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        b: &Branch,
    ) -> Result<(String, Fields), String> {
        let numbers = s.numbers;
        let mut after = before.clone();
        let target = numbers.number(self.state(&b.target)?);
        after.insert(STATE.into(), Held::One(target));
        for w in &b.writes {
            let x = self.term(s, before, names, &w.value)?;
            after.insert(w.attribute.clone(), Held::One(x));
        }
        let mut broken = Vec::new();
        for u in &b.updates {
            let value = match &u.value {
                Some(v) => Some(self.term(s, before, names, v)?),
                None => None,
            };
            let Some(Held::List(count, items)) = after.get_mut(&u.list) else {
                return Err("a change of no list".into());
            };
            let Some(v) = value else {
                *count = numbers.number(0);
                continue;
            };
            let n = s.number_named(count);
            broken.push(numbers.at_most(&numbers.number(items.len() as i64), &n));
            let sort = if self.of_truths(&u.list) {
                "Bool"
            } else {
                numbers.sort()
            };
            for (i, x) in items.iter_mut().enumerate() {
                let here = format!("(= {n} {})", numbers.number(i as i64));
                *x = s.named(sort, &format!("(ite {here} {v} {x})"));
            }
            let more = s.calculated(&Operator::Add, &n, &numbers.number(1));
            *count = s.number_named(&more);
        }
        let mut refuses = Vec::new();
        for c in &b.calls {
            let mut operations = self.model.operations.iter();
            let op = operations.find(|o| o.id == c.operation);
            let op = op.ok_or("a call of no operation")?;
            let (result, no) = if op.cases.is_empty() {
                let (result, no) = self.outside_call(s, before, names, op, &c.arguments)?;
                if let Some(r) = &op.result.range {
                    let within = numbers.between(&result, r.min, r.max);
                    let given = no
                        .as_ref()
                        .map_or("true".into(), |no| format!("(not {no})"));
                    broken.push(format!("(and {given} (not {within}))"));
                }
                (result, no)
            } else {
                self.library(s, before, names, op, &c.arguments)?
            };
            refuses.extend(no);
            after.insert(c.attribute.clone(), Held::One(result));
        }
        let kept = self.keeps(s, &after)?;
        let (ok, wrong) = (numbers.number(OK), numbers.number(RULE_BROKEN));
        let mut answer = format!("(ite {kept} {ok} {wrong})");
        for r in &refuses {
            answer = format!("(ite {r} {} {answer})", numbers.number(REFUSED));
        }
        for r in &broken {
            answer = format!("(ite {r} {wrong} {answer})");
        }
        Ok((s.number_named(&answer), after))
    }

    /// Whether a list is one of truth values.
    fn of_truths(&self, list: &str) -> bool {
        let v = self.class.values.iter().find(|v| v.attr.id == list);
        v.is_some_and(|v| v.kind == Kind::BoolKind)
    }

    /// The call of an integrator's function: what it gives and, where it may
    /// refuse, whether it does. An element after the last reads as 0.
    fn outside_call(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        op: &Operation,
        arguments: &[Value],
    ) -> Result<(String, Option<String>), String> {
        let numbers = s.numbers;
        let mut terms = Vec::new();
        for (p, a) in op.params.iter().zip(arguments) {
            let (Some(n), Value::Field { attribute }) = (p.capacity, a) else {
                let x = self.term(s, before, names, a)?;
                terms.push(if prim(&p.r#type) == Some(&PrimType::Bool) {
                    from_truth(numbers, &x)
                } else {
                    x
                });
                continue;
            };
            let Some(Held::List(count, items)) = before.get(attribute) else {
                return Err("a list argument that is no list".into());
            };
            terms.push(count.clone());
            let truths = self.of_truths(attribute);
            for i in 0..n as usize {
                terms.push(match items.get(i) {
                    Some(x) if truths => from_truth(numbers, x),
                    Some(x) => x.clone(),
                    None => numbers.number(0),
                });
            }
        }
        let terms: Vec<String> = terms.iter().map(|x| numbers.widened(x)).collect();
        let call = |f: String| match terms.as_slice() {
            [] => f,
            _ => format!("({f} {})", terms.join(" ")),
        };
        let name = snake(&op.name);
        let zero = numbers.number(0);
        let result = s.number_named(&call(format!("{UNKNOWN}{name}")));
        let result = if boolean(op) {
            format!("(distinct {result} {zero})")
        } else {
            result
        };
        let no = op.refuses.then(|| {
            let no = call(format!("{UNKNOWN}{name}_refuses"));
            s.truth_named(&format!("(distinct {no} {zero})"))
        });
        Ok((result, no))
    }

    /// What an operation defined by cases gives, and when it refuses.
    fn library(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        op: &Operation,
        arguments: &[Value],
    ) -> Result<(String, Option<String>), String> {
        let mut computations = self.procedures.computations.iter();
        let c = computations.find(|c| c.operation == op.id);
        let c = c.ok_or("an operation without its cases")?;
        let mut inner = Names::new();
        for (p, a) in op.params.iter().zip(arguments) {
            let term = self.term(s, before, names, a)?;
            inner.push((p.name.clone(), term));
        }
        let (sort, none) = if boolean(op) {
            ("Bool", "false".to_string())
        } else {
            (s.numbers.sort(), s.numbers.number(0))
        };
        let mut result = none;
        let mut refuses = "false".to_string();
        for case in c.cases.iter().rev() {
            let when = match &case.condition {
                Some(c) => self.term(s, before, &inner, c)?,
                None => "true".into(),
            };
            let no = case.result.is_none();
            if let Some(r) = &case.result {
                let r = self.term(s, before, &inner, r)?;
                result = format!("(ite {when} {r} {result})");
            }
            refuses = format!("(ite {when} {no} {refuses})");
        }
        let result = s.named(sort, &result);
        Ok((result, op.refuses.then_some(refuses)))
    }

    /// The queries of the class, by their place among the selections.
    pub fn queries(&self) -> Vec<(usize, &Query)> {
        let selections = self.procedures.selections.iter().enumerate();
        let mine = selections.filter(|(_, x)| x.class == self.class.class.id);
        let found = mine.filter_map(|(k, x)| {
            let q = self.model.queries.iter().find(|q| q.id == x.query)?;
            Some((k, q))
        });
        found.collect()
    }

    /// The arguments of a query, as [`Meaning::arguments`] gives an event's.
    pub fn asked(&self, s: &mut Script, q: &Query) -> (Names, Vec<String>, String) {
        let kind = |t: &TypeRef| match t {
            TypeRef::EnumTypeRef { target } => Kind::EnumKind {
                enumeration: target.clone(),
            },
            _ if prim(t) == Some(&PrimType::Bool) => Kind::BoolKind,
            _ => Kind::IntKind {
                range: bounded::Range {
                    min: bounded::INT32_MIN,
                    max: bounded::INT32_MAX,
                },
            },
        };
        let kinds = q.params.iter().map(|p| (p.name.clone(), kind(&p.r#type)));
        self.given(s, kinds.collect())
    }

    /// Which elements of its list a query gives.
    pub fn query(
        &self,
        s: &mut Script,
        object: &Fields,
        names: &Names,
        k: usize,
    ) -> Result<Given, String> {
        let numbers = s.numbers;
        let selection = &self.procedures.selections[k];
        let q = self.model.queries.iter().find(|q| q.id == selection.query);
        let q = q.ok_or("a query the model does not have")?;
        s.note(&format!("the query `{}`", q.name));
        let mut outside = Vec::new();
        for (p, (_, x)) in q.params.iter().zip(names) {
            if let Some(r) = &p.range {
                outside.push(format!("(not {})", numbers.between(x, r.min, r.max)));
            }
        }
        let outside = s.truth_named(&any(&outside));
        let Some(Held::List(count, items)) = object.get(&selection.list) else {
            return Err("a query of no list".into());
        };
        let mut positions = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let mut names = names.clone();
            names.push((selection.element.clone(), item.clone()));
            s.when = format!("(not {outside})");
            let meets = match &selection.condition {
                Some(c) => self.term(s, object, &names, c)?,
                None => "true".into(),
            };
            s.when = "true".into();
            let here = numbers.less(&numbers.number(i as i64), count);
            positions.push(s.truth_named(&format!("(and (not {outside}) {here} {meets})")));
        }
        Ok(Given { outside, positions })
    }

    /// A value as a term, read from an object.
    #[allow(clippy::too_many_lines)] // one arm for each kind of value
    fn term(
        &self,
        s: &mut Script,
        object: &Fields,
        names: &Names,
        v: &Value,
    ) -> Result<String, String> {
        let numbers = s.numbers;
        let zero = numbers.number(0);
        let list = |id: &str| match object.get(id) {
            Some(Held::List(n, items)) => Ok((n.clone(), items.clone())),
            _ => Err(format!("{id} is no list")),
        };
        let here = |i: usize, n: &str| numbers.less(&numbers.number(i as i64), n);
        // The term of each element of a list, with the element named.
        let each = |s: &mut Script, id: &str, variable: &str, body: &Value| {
            let (n, items) = list(id)?;
            let mut out = Vec::new();
            for (i, x) in items.iter().enumerate() {
                let mut names = names.clone();
                names.push((variable.to_string(), x.clone()));
                out.push((here(i, &n), self.term(s, object, &names, body)?));
            }
            Ok::<_, String>(out)
        };
        Ok(match v {
            Value::Truth { value } => value.to_string(),
            Value::Constant { value } => {
                if i32::try_from(*value).is_err() {
                    return Err(format!("{value} is not within 32 bits"));
                }
                numbers.number(*value)
            }
            Value::Literal { literal } => numbers.number(self.literal(literal)?),
            Value::Field { attribute } => match object.get(attribute) {
                Some(Held::One(x)) => x.clone(),
                _ => return Err(format!("{attribute} is not one value")),
            },
            Value::Name { name } => {
                let found = names.iter().rev().find(|(n, _)| n == name);
                let found = found.ok_or_else(|| format!("no value named {name}"))?;
                found.1.clone()
            }
            Value::Unary { operator, operand } => {
                let x = self.term(s, object, names, operand)?;
                match operator {
                    Operator::Not => format!("(not {x})"),
                    _ => s.calculated(&Operator::Sub, &zero, &x),
                }
            }
            Value::Binary {
                operator,
                left,
                right,
            } => {
                let l = self.term(s, object, names, left)?;
                let r = self.term(s, object, names, right)?;
                match operator {
                    Operator::Add | Operator::Sub | Operator::Neg | Operator::Mul => {
                        s.calculated(operator, &l, &r)
                    }
                    Operator::Eq => format!("(= {l} {r})"),
                    Operator::Ne | Operator::Not => format!("(distinct {l} {r})"),
                    Operator::Lt => numbers.less(&l, &r),
                    Operator::Le => numbers.at_most(&l, &r),
                    Operator::Gt => numbers.less(&r, &l),
                    Operator::Ge => numbers.at_most(&r, &l),
                    Operator::And => format!("(and {l} {r})"),
                    Operator::Or => format!("(or {l} {r})"),
                }
            }
            Value::Choice {
                condition,
                chosen,
                other,
            } => {
                let c = self.term(s, object, names, condition)?;
                let x = self.term(s, object, names, chosen)?;
                let y = self.term(s, object, names, other)?;
                format!("(ite {c} {x} {y})")
            }
            Value::Count { list: l } => list(l)?.0,
            Value::Total { list: l } => {
                let (n, items) = list(l)?;
                let terms = items.iter().enumerate();
                let terms = terms.map(|(i, x)| format!("(ite {} {x} {zero})", here(i, &n)));
                let terms: Vec<String> = terms.collect();
                s.sum(&terms)
            }
            Value::Accumulate {
                variable,
                list: l,
                value,
                ..
            } => {
                let terms = each(s, l, variable, value)?;
                let terms = terms.iter().map(|(h, x)| format!("(ite {h} {x} {zero})"));
                let terms: Vec<String> = terms.collect();
                s.sum(&terms)
            }
            Value::Exists {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(and {h} {x})"));
                any(&terms.collect::<Vec<_>>())
            }
            Value::ForAll {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(or (not {h}) {x})"));
                all(&terms.collect::<Vec<_>>())
            }
            Value::Pick {
                list: l,
                largest,
                empty,
            } => {
                let (n, items) = list(l)?;
                let mut best = numbers.number(*empty);
                for (i, x) in items.iter().enumerate() {
                    let better = if *largest {
                        numbers.less(&best, x)
                    } else {
                        numbers.less(x, &best)
                    };
                    // The first element, whatever the value of an empty list.
                    let better = if i == 0 { "true" } else { &better };
                    let best_now = format!("(ite (and {} {better}) {x} {best})", here(i, &n));
                    best = s.number_named(&best_now);
                }
                best
            }
            // The gate proved the list is not empty where an end is read.
            Value::Item { list: l, last } => {
                let (n, items) = list(l)?;
                let mut x = items.first().ok_or("a list of nothing")?.clone();
                if *last {
                    for (i, item) in items.iter().enumerate().skip(1) {
                        x = format!("(ite {} {item} {x})", here(i, &n));
                    }
                }
                x
            }
            Value::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
                ..
            } => {
                let start = self.term(s, object, names, start)?;
                let mut x = s.number_named(&start);
                for _ in 0..*rounds {
                    let mut names = names.clone();
                    names.push((var.clone(), x.clone()));
                    let ends = self.term(s, object, &names, stop)?;
                    let next = self.term(s, object, &names, step)?;
                    x = s.number_named(&format!("(ite {ends} {x} {next})"));
                }
                x
            }
            other => {
                return Err(format!("not written for the solver yet: {other:?}"));
            }
        })
    }
}

/// A number read as a truth value.
fn truth(numbers: Numbers, x: &str) -> String {
    format!("(= {x} {})", numbers.number(1))
}

/// A truth value as a number.
pub fn from_truth(numbers: Numbers, x: &str) -> String {
    format!("(ite {x} {} {})", numbers.number(1), numbers.number(0))
}

fn prim(t: &TypeRef) -> Option<&PrimType> {
    match t {
        TypeRef::PrimTypeRef { prim } => Some(prim),
        _ => None,
    }
}

fn boolean(op: &Operation) -> bool {
    prim(&op.result.r#type) == Some(&PrimType::Bool)
}
