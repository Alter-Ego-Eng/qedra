//! Whether two versions of a model's procedures do the same (roadmap step
//! 62b): a deliberate fault that no proof and no test finds may be no fault
//! at all, and that is proved here, never assumed. Each event is written
//! twice in SMT-LIB, over the integers, from the same object and arguments,
//! and an SMT solver (z3) is asked for an object that keeps the ranges and
//! the rules and that the two versions treat differently; `unsat` is the
//! proof that there is none.
//!
//! The encoding is made directly from the procedures as the transformation
//! gives them: it shares nothing with the targets' rewrites, printers and
//! contracts. The integrator's functions are functions nothing is known of,
//! but that equal arguments give equal results.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process::Command;
use std::time::Duration;

use qed_cartridge_api::bounded::{self, BoundedClass, Kind};
use qed_cartridge_api::procedure::{Branch, Operator, Procedure, Procedures, Rule, Value};
use qed_model::ir::{Model, Operation, PrimType, TypeRef};

use crate::process::run_within;

/// What the solver says of two versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Proved to do the same.
    Same,
    /// Some object and arguments tell them apart.
    Differs,
    /// Neither, and why.
    Unknown(String),
}

impl Verdict {
    /// Differs when one part does, the same only when every part is.
    fn and(self, other: Verdict) -> Verdict {
        match (self, other) {
            (Verdict::Differs, _) | (_, Verdict::Differs) => Verdict::Differs,
            (Verdict::Unknown(w), _) | (_, Verdict::Unknown(w)) => Verdict::Unknown(w),
            _ => Verdict::Same,
        }
    }
}

/// Two versions of the procedures of a class compared, each part that a
/// caller can call apart: a circuit has no function that checks the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    /// The events, on objects that keep the ranges and the rules.
    pub events: Verdict,
    /// The function that checks the rules, on any object.
    pub rules: Verdict,
    /// The queries, on objects that keep the ranges and the rules.
    pub queries: Verdict,
}

/// Compare two versions of a model's procedures, before any rewrite.
pub fn compare(
    model: &Model,
    original: &Procedures,
    other: &Procedures,
) -> Result<Compared, String> {
    let classes =
        bounded::classes(model, qed_cartridge_api::targets::c()).map_err(|e| e.to_string())?;
    let mut out = Compared {
        events: Verdict::Same,
        rules: Verdict::Same,
        queries: Verdict::Same,
    };
    let everywhere = original.rules != other.rules || original.computations != other.computations;
    for class in &classes {
        let side = |p| Side { model, class, p };
        let (one, two) = (side(original), side(other));
        for (e, _) in class.events.iter().enumerate() {
            if everywhere || one.procedure(e) != two.procedure(e) {
                let v = decided(event(&one, &two, e));
                out.events = out.events.and(v);
            }
        }
        if one.rules() != two.rules() {
            let v = decided(rules(&one, &two));
            out.rules = out.rules.and(v);
        }
        for (s, selection) in original.selections.iter().enumerate() {
            if selection.class == class.class.id && other.selections[s] != *selection {
                let v = decided(query(&one, &two, s));
                out.queries = out.queries.and(v);
            }
        }
    }
    Ok(out)
}

/// The solver's answer to a script that asks for a difference.
fn decided(script: Result<String, String>) -> Verdict {
    let script = match script {
        Ok(s) => s,
        Err(w) => return Verdict::Unknown(w),
    };
    let mut z3 = Command::new(std::env::var("QED_SMT_SOLVER").unwrap_or_else(|_| "z3".into()));
    z3.args(["-in", "-T:60"]);
    match run_within(z3, Some(script), Duration::from_secs(90), "z3") {
        Err(e) => Verdict::Unknown(e),
        Ok(out) => match String::from_utf8_lossy(&out.stdout).trim() {
            "unsat" => Verdict::Same,
            "sat" => Verdict::Differs,
            w => Verdict::Unknown(format!("z3: {}", w.lines().next().unwrap_or("no answer"))),
        },
    }
}

/// An attribute as terms: its value, or a list's count and elements.
#[derive(Clone)]
enum Held {
    One(String),
    List(String, Vec<String>),
}

type Fields = BTreeMap<String, Held>;
type Names = Vec<(String, String)>;

/// One version of the procedures of a class.
struct Side<'a> {
    model: &'a Model,
    class: &'a BoundedClass<'a>,
    p: &'a Procedures,
}

/// A script being written.
#[derive(Default)]
struct Script {
    text: String,
    fresh: usize,
}

impl Script {
    /// A name for a term, so that no term is written twice.
    fn named(&mut self, sort: &str, term: &str) -> String {
        self.fresh += 1;
        let name = format!("t{}", self.fresh);
        let _ = writeln!(self.text, "(define-fun {name} () {sort} {term})");
        name
    }

    fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
    }
}

fn number(n: i64) -> String {
    if n < 0 {
        format!("(- {})", n.unsigned_abs())
    } else {
        n.to_string()
    }
}

fn all(parts: &[String]) -> String {
    match parts {
        [] => "true".into(),
        [one] => one.clone(),
        _ => format!("(and {})", parts.join(" ")),
    }
}

/// Between bounds.
fn between(x: &str, min: i64, max: i64) -> String {
    format!("(<= {} {x} {})", number(min), number(max))
}

const SORTS: [&str; 2] = ["Int", "Bool"];

fn sort(k: &Kind) -> &'static str {
    SORTS[usize::from(matches!(k, Kind::BoolKind))]
}

/// One event of the two versions, from any object that keeps the original's
/// ranges and rules, with any arguments: a different answer or object.
fn event(one: &Side<'_>, two: &Side<'_>, e: usize) -> Result<String, String> {
    let mut s = Script::default();
    let before = one.object(&mut s);
    let valid = one.keeps(&mut s, &before, true)?;
    s.line(&format!("(assert {valid})"));
    let names = one.arguments(&mut s, e);
    one.externals(&mut s)?;
    let (a, after_a) = one.perform(&mut s, &before, &names, e)?;
    let (b, after_b) = two.perform(&mut s, &before, &names, e)?;
    let mut same = vec![format!("(= {a} {b})")];
    for (x, y) in after_a.iter().zip(&after_b) {
        match (x, y) {
            ((_, Held::One(x)), (_, Held::One(y))) => same.push(format!("(= {x} {y})")),
            ((_, Held::List(n, x)), (_, Held::List(m, y))) => {
                same.push(format!("(= {n} {m})"));
                for (i, (x, y)) in x.iter().zip(y).enumerate() {
                    same.push(format!("(or (>= {i} {n}) (= {x} {y}))"));
                }
            }
            _ => return Err("the versions hold different values".into()),
        }
    }
    s.line(&format!("(assert (not {}))\n(check-sat)", all(&same)));
    Ok(s.text)
}

/// The check of the rules, on any object at all.
fn rules(one: &Side<'_>, two: &Side<'_>) -> Result<String, String> {
    let mut s = Script::default();
    let object = one.object(&mut s);
    let a = one.keeps(&mut s, &object, true)?;
    let b = two.keeps(&mut s, &object, true)?;
    s.line(&format!("(assert (not (= {a} {b})))\n(check-sat)"));
    Ok(s.text)
}

/// Which values of its list a query gives.
fn query(one: &Side<'_>, two: &Side<'_>, k: usize) -> Result<String, String> {
    let mut s = Script::default();
    let object = one.object(&mut s);
    let valid = one.keeps(&mut s, &object, true)?;
    s.line(&format!("(assert {valid})"));
    let selection = &one.p.selections[k];
    let q = one.model.queries.iter().find(|q| q.id == selection.query);
    let q = q.ok_or("a query the model does not have")?;
    let mut names = Names::new();
    for p in &q.params {
        let bool = p.r#type
            == TypeRef::PrimTypeRef {
                prim: PrimType::Bool,
            };
        let name = format!("a_{}", names.len());
        s.line(&format!(
            "(declare-const {name} {})",
            SORTS[usize::from(bool)]
        ));
        if let Some(r) = &p.range {
            s.line(&format!("(assert {})", between(&name, r.min, r.max)));
        }
        names.push((p.name.clone(), name));
    }
    let Some(Held::List(count, items)) = object.get(&selection.list).cloned() else {
        return Err("a query of no list".into());
    };
    let mut same = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let mut given = Vec::new();
        for side in [one, two] {
            let mut names = names.clone();
            names.push((selection.element.clone(), item.clone()));
            given.push(match &side.p.selections[k].condition {
                Some(c) => side.term(&mut s, &object, &names, c)?,
                None => "true".into(),
            });
        }
        same.push(format!(
            "(or (>= {i} {count}) (= {} {}))",
            given[0], given[1]
        ));
    }
    s.line(&format!("(assert (not {}))\n(check-sat)", all(&same)));
    Ok(s.text)
}

/// The answers of an event, numbered.
const OK: u8 = 0;
const OUT_OF_RANGE: u8 = 1;
const NOT_ALLOWED: u8 = 2;
const REFUSED: u8 = 3;
const RULE_BROKEN: u8 = 4;

/// The state, held like an attribute.
const STATE: &str = "";

impl Side<'_> {
    fn procedure(&self, e: usize) -> Option<&Procedure> {
        let machine = self
            .p
            .machines
            .iter()
            .find(|m| m.class == self.class.class.id)?;
        let name = &self.class.events[e].name;
        machine.procedures.iter().find(|p| p.event == *name)
    }

    fn rules(&self) -> Vec<&Rule> {
        let mine = |r: &&Rule| r.class == self.class.class.id;
        self.p.rules.iter().filter(mine).collect()
    }

    fn state(&self, id: &str) -> Result<usize, String> {
        let m = self.class.machine.ok_or("no state machine")?;
        let i = m.states.iter().position(|s| s.id == id);
        i.ok_or_else(|| format!("no state {id}"))
    }

    fn enumeration(&self, id: &str) -> usize {
        let e = self.model.enums.iter().find(|e| e.id == id);
        e.map_or(1, |e| e.literals.len())
    }

    /// An object: any value of each sort.
    fn object(&self, s: &mut Script) -> Fields {
        let mut fields = Fields::new();
        s.line("(declare-const s_state Int)");
        fields.insert(STATE.into(), Held::One("s_state".into()));
        for (i, v) in self.class.values.iter().enumerate() {
            let sort = sort(&v.kind);
            let held = match v.capacity {
                None => {
                    s.line(&format!("(declare-const s_{i} {sort})"));
                    Held::One(format!("s_{i}"))
                }
                Some(n) => {
                    s.line(&format!("(declare-const s_{i}_count Int)"));
                    let items: Vec<String> = (0..n).map(|p| format!("s_{i}_{p}")).collect();
                    for x in &items {
                        s.line(&format!("(declare-const {x} {sort})"));
                    }
                    Held::List(format!("s_{i}_count"), items)
                }
            };
            fields.insert(v.attr.id.clone(), held);
        }
        fields
    }

    /// The arguments of an event, in any value of their sorts.
    fn arguments(&self, s: &mut Script, e: usize) -> Names {
        let event = &self.class.events[e];
        let mut names = Names::new();
        for (p, k) in event.params.iter().zip(&event.kinds) {
            let name = format!("a_{}", names.len());
            s.line(&format!("(declare-const {name} {})", sort(k)));
            if let Kind::EnumKind { enumeration } = k {
                let n = self.enumeration(enumeration) as i64;
                s.line(&format!("(assert {})", between(&name, 0, n - 1)));
            }
            names.push((p.name.clone(), name));
        }
        names
    }

    /// Whether the ranges hold, with the state one of the machine's, and,
    /// asked for, the rules.
    fn keeps(&self, s: &mut Script, object: &Fields, rules: bool) -> Result<String, String> {
        let mut parts = Vec::new();
        if let (Some(m), Some(Held::One(state))) = (self.class.machine, object.get(STATE)) {
            parts.push(between(state, 0, m.states.len() as i64 - 1));
        }
        for v in &self.class.values {
            let range = |x: &str| match &v.kind {
                Kind::IntKind { .. } => bounded::range(&v.kind).map(|r| between(x, r.min, r.max)),
                Kind::BoolKind => None,
                Kind::EnumKind { enumeration } => {
                    Some(between(x, 0, self.enumeration(enumeration) as i64 - 1))
                }
            };
            match object.get(&v.attr.id) {
                Some(Held::One(x)) => parts.extend(range(x)),
                Some(Held::List(n, items)) => {
                    parts.push(between(n, 0, items.len() as i64));
                    for (i, x) in items.iter().enumerate() {
                        parts.extend(range(x).map(|r| format!("(or (>= {i} {n}) {r})")));
                    }
                }
                None => return Err(format!("no value for {}", v.attr.id)),
            }
        }
        if rules {
            for r in self.rules() {
                parts.push(self.term(s, object, &Names::new(), &r.value)?);
            }
        }
        Ok(s.named("Bool", &all(&parts)))
    }

    /// The functions the integrator provides: what each gives, and whether
    /// it refuses.
    fn externals(&self, s: &mut Script) -> Result<(), String> {
        for (k, op) in self.model.operations.iter().enumerate() {
            if !op.cases.is_empty() {
                continue;
            }
            let mut sorts = Vec::new();
            for p in &op.params {
                let bool = p.r#type
                    == TypeRef::PrimTypeRef {
                        prim: PrimType::Bool,
                    };
                let sort = SORTS[usize::from(bool)];
                match p.capacity {
                    None => sorts.push(sort),
                    Some(n) => {
                        sorts.push("Int");
                        sorts.extend((0..n).map(|_| sort));
                    }
                }
            }
            let sorts = sorts.join(" ");
            let result = SORTS[usize::from(boolean(op))];
            s.line(&format!("(declare-fun f_{k} ({sorts}) {result})"));
            s.line(&format!("(declare-fun f_{k}_refuses ({sorts}) Bool)"));
        }
        Ok(())
    }

    /// The answer of an event and the object after it.
    fn perform(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        e: usize,
    ) -> Result<(String, Fields), String> {
        let p = self.procedure(e).ok_or("an event without a procedure")?;
        let Some(Held::One(state)) = before.get(STATE) else {
            return Err("no state".into());
        };
        let mut outside = Vec::new();
        for a in &p.arguments {
            if let (Some(r), Some((_, x))) = (&a.range, names.iter().find(|(n, _)| *n == a.name)) {
                outside.push(format!("(not {})", between(x, r.min, r.max)));
            }
        }
        // Whether each branch is the one taken, its answer and its object.
        let mut taken = Vec::new();
        let mut free = vec!["true".to_string()];
        free.extend(outside.iter().map(|o| format!("(not {o})")));
        for b in &p.branches {
            let mut when = free.clone();
            when.push(format!("(= {state} {})", self.state(&b.source)?));
            if let Some(c) = b.condition.as_ref().filter(|_| b.guarded) {
                when.push(self.term(s, before, names, c)?);
            }
            let when = s.named("Bool", &all(&when));
            free.push(format!("(not {when})"));
            let (answer, after) = self.branch(s, before, names, b)?;
            taken.push((when, answer, after));
        }
        let mut refused = Vec::new();
        for r in &p.refused {
            refused.push(format!("(= {state} {})", self.state(r)?));
        }
        let mut answer = NOT_ALLOWED.to_string();
        for r in &refused {
            answer = format!("(ite {r} {REFUSED} {answer})");
        }
        for (when, a, _) in taken.iter().rev() {
            answer = format!("(ite {when} {a} {answer})");
        }
        for o in &outside {
            answer = format!("(ite {o} {OUT_OF_RANGE} {answer})");
        }
        let answer = s.named("Int", &answer);
        let mut after = before.clone();
        for (when, a, object) in &taken {
            let when = s.named("Bool", &format!("(and {when} (= {a} {OK}))"));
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
        Ok((answer, after))
    }

    /// What a branch does once taken: its answer and its object.
    fn branch(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        b: &Branch,
    ) -> Result<(String, Fields), String> {
        let mut after = before.clone();
        after.insert(STATE.into(), Held::One(self.state(&b.target)?.to_string()));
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
                *count = "0".into();
                continue;
            };
            let n = s.named("Int", count);
            broken.push(format!("(>= {n} {})", items.len()));
            for (i, x) in items.iter_mut().enumerate() {
                *x = s.named(
                    self.item_sort(&u.list),
                    &format!("(ite (= {n} {i}) {v} {x})"),
                );
            }
            *count = s.named("Int", &format!("(+ {n} 1)"));
        }
        let mut refuses = Vec::new();
        for c in &b.calls {
            let k = self
                .model
                .operations
                .iter()
                .position(|o| o.id == c.operation);
            let k = k.ok_or("a call of no operation")?;
            let op = &self.model.operations[k];
            let (result, no) = if op.cases.is_empty() {
                let mut terms = Vec::new();
                for (p, a) in op.params.iter().zip(&c.arguments) {
                    terms.extend(self.passed(s, before, names, p.capacity, a)?);
                }
                let call = |f: String| {
                    if terms.is_empty() {
                        f
                    } else {
                        format!("({f} {})", terms.join(" "))
                    }
                };
                let result = call(format!("f_{k}"));
                if let Some(r) = &op.result.range {
                    let refuses = if op.refuses {
                        call(format!("f_{k}_refuses"))
                    } else {
                        "false".into()
                    };
                    broken.push(format!(
                        "(and (not {refuses}) (not {}))",
                        between(&result, r.min, r.max)
                    ));
                }
                let no = op.refuses.then(|| call(format!("f_{k}_refuses")));
                (result, no)
            } else {
                self.library(s, before, names, op, &c.arguments)?
            };
            refuses.extend(no);
            after.insert(c.attribute.clone(), Held::One(result));
        }
        let kept = self.keeps(s, &after, true)?;
        let mut answer = format!("(ite {kept} {OK} {RULE_BROKEN})");
        for r in &refuses {
            answer = format!("(ite {r} {REFUSED} {answer})");
        }
        for r in &broken {
            answer = format!("(ite {r} {RULE_BROKEN} {answer})");
        }
        Ok((s.named("Int", &answer), after))
    }

    fn item_sort(&self, list: &str) -> &'static str {
        let v = self.class.values.iter().find(|v| v.attr.id == list);
        v.map_or("Int", |v| sort(&v.kind))
    }

    /// An argument given to an integrator's function: a list as its count
    /// and as many elements as the function can take, 0 after the last.
    fn passed(
        &self,
        s: &mut Script,
        before: &Fields,
        names: &Names,
        capacity: Option<i64>,
        a: &Value,
    ) -> Result<Vec<String>, String> {
        let (Some(n), Value::Field { attribute }) = (capacity, a) else {
            return Ok(vec![self.term(s, before, names, a)?]);
        };
        let Some(Held::List(count, items)) = before.get(attribute) else {
            return Err("a list argument that is no list".into());
        };
        let none = if self.item_sort(attribute) == "Bool" {
            "false"
        } else {
            "0"
        };
        let mut out = vec![count.clone()];
        for i in 0..n as usize {
            out.push(match items.get(i) {
                Some(x) => format!("(ite (< {i} {count}) {x} {none})"),
                None => none.into(),
            });
        }
        Ok(out)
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
        let c = self.p.computations.iter().find(|c| c.operation == op.id);
        let c = c.ok_or("an operation without its cases")?;
        let mut inner = Names::new();
        for (p, a) in op.params.iter().zip(arguments) {
            let term = self.term(s, before, names, a)?;
            inner.push((p.name.clone(), term));
        }
        let bool = boolean(op);
        let mut result = if bool { "false" } else { "0" }.to_string();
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
        let result = s.named(SORTS[usize::from(bool)], &result);
        Ok((result, op.refuses.then_some(refuses)))
    }

    /// A value as a term, read from an object.
    fn term(
        &self,
        s: &mut Script,
        object: &Fields,
        names: &Names,
        v: &Value,
    ) -> Result<String, String> {
        let list = |id: &str| match object.get(id) {
            Some(Held::List(n, items)) => Ok((n.clone(), items.clone())),
            _ => Err(format!("{id} is no list")),
        };
        // The term of each element of a list, with the element named.
        let each = |s: &mut Script, id: &str, variable: &str, body: &Value| {
            let (n, items) = list(id)?;
            let mut out = Vec::new();
            for (i, x) in items.iter().enumerate() {
                let mut names = names.clone();
                names.push((variable.to_string(), x.clone()));
                out.push((format!("(< {i} {n})"), self.term(s, object, &names, body)?));
            }
            Ok::<_, String>(out)
        };
        Ok(match v {
            Value::Truth { value } => value.to_string(),
            Value::Constant { value } => number(*value),
            Value::Literal { literal } => {
                let mut found = self
                    .model
                    .enums
                    .iter()
                    .filter_map(|e| e.literals.iter().position(|l| l.id == *literal));
                found.next().ok_or("no such value")?.to_string()
            }
            Value::Field { attribute } => match object.get(attribute) {
                Some(Held::One(x)) => x.clone(),
                _ => return Err(format!("{attribute} is not one value")),
            },
            Value::Name { name } => {
                let found = names.iter().rev().find(|(n, _)| n == name);
                found
                    .ok_or_else(|| format!("no value named {name}"))?
                    .1
                    .clone()
            }
            Value::Unary { operator, operand } => {
                let x = self.term(s, object, names, operand)?;
                match operator {
                    Operator::Not => format!("(not {x})"),
                    _ => format!("(- {x})"),
                }
            }
            Value::Binary {
                operator,
                left,
                right,
            } => {
                let l = self.term(s, object, names, left)?;
                let r = self.term(s, object, names, right)?;
                let o = match operator {
                    Operator::Add => "+",
                    Operator::Sub | Operator::Neg => "-",
                    Operator::Mul => "*",
                    Operator::Eq => "=",
                    Operator::Ne | Operator::Not => "distinct",
                    Operator::Lt => "<",
                    Operator::Le => "<=",
                    Operator::Gt => ">",
                    Operator::Ge => ">=",
                    Operator::And => "and",
                    Operator::Or => "or",
                };
                format!("({o} {l} {r})")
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
                let terms = terms.map(|(i, x)| format!("(ite (< {i} {n}) {x} 0)"));
                s.named(
                    "Int",
                    &format!("(+ 0 0 {})", terms.collect::<Vec<_>>().join(" ")),
                )
            }
            Value::Accumulate {
                variable,
                list: l,
                value,
                ..
            } => {
                let terms = each(s, l, variable, value)?;
                let terms = terms.iter().map(|(h, x)| format!("(ite {h} {x} 0)"));
                s.named(
                    "Int",
                    &format!("(+ 0 0 {})", terms.collect::<Vec<_>>().join(" ")),
                )
            }
            Value::Exists {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(and {h} {x})"));
                format!("(or false {})", terms.collect::<Vec<_>>().join(" "))
            }
            Value::ForAll {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(or (not {h}) {x})"));
                format!("(and true {})", terms.collect::<Vec<_>>().join(" "))
            }
            Value::Pick {
                list: l,
                largest,
                empty,
            } => {
                let (n, items) = list(l)?;
                let o = if *largest { ">" } else { "<" };
                let mut best = number(*empty);
                for (i, x) in items.iter().enumerate() {
                    // The first element, whatever the value of an empty list.
                    let better = if i == 0 {
                        format!("(< 0 {n})")
                    } else {
                        format!("(and (< {i} {n}) ({o} {x} {best}))")
                    };
                    best = s.named("Int", &format!("(ite {better} {x} {best})"));
                }
                best
            }
            // The gate proved the list is not empty where an end is read.
            Value::Item { list: l, last } => {
                let (n, items) = list(l)?;
                let first = items.first().ok_or("a list of nothing")?.clone();
                let mut x = first;
                if *last {
                    for (i, item) in items.iter().enumerate().skip(1) {
                        x = format!("(ite (< {i} {n}) {item} {x})");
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
                let mut x = s.named("Int", &start);
                for _ in 0..*rounds {
                    let mut names = names.clone();
                    names.push((var.clone(), x.clone()));
                    let ends = self.term(s, object, &names, stop)?;
                    let next = self.term(s, object, &names, step)?;
                    x = s.named("Int", &format!("(ite {ends} {x} {next})"));
                }
                x
            }
            other => {
                return Err(format!("not written for the solver yet: {other:?}"));
            }
        })
    }
}

fn boolean(op: &Operation) -> bool {
    op.result.r#type
        == TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        }
}
