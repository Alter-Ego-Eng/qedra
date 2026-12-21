//! The `rust-no-std` cartridge: a `#![no_std]` Rust crate from the domain
//! model, for microcontrollers and as the core of WebAssembly components.
//!
//! - No heap, no `unsafe` (`#![forbid(unsafe_code)]`), no panics: every event
//!   returns `Result<(), Refusal>`.
//! - Fixed-width integer types chosen from the ranges; fields are private, so
//!   the ranges and rules can only change through events.
//! - Calculations in `i32`, which the gate proves cannot overflow
//!   (`R.Overflow`); results converted back with `TryFrom`, which the gate
//!   proves cannot fail (`R.EffectRange`): a failure would be refused as a
//!   broken rule, never a panic.
//! - An event works on a copy: effects read the values from before the
//!   event, the rules are checked on the copy, and the object changes only
//!   if they hold.
//! - Each branch carries the id of the transition it implements.
//! - A list (`list of at most N`) is a `List<T, N>`: an array and a length,
//!   with no heap; the gate proves that adding never exceeds the maximum
//!   (`R.ListFull`).
//!
//! The output is rustfmt- and clippy-clean.

use std::cell::RefCell;
use std::collections::BTreeSet;

use qed_cartridge_api::bounded::Range;
use qed_cartridge_api::bounded::{self, BoundedClass, Event, Kind, unsupported, words, words_num};
use qed_cartridge_api::procedure::{
    self, Branch, Invocation, Machine, Operator, Procedure, Value, lower,
};
use qed_cartridge_api::rust::{ident, idiom, int, pascal, snake};
use qed_cartridge_api::targets::{self, Outcome, Status, StorageType};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input, doc};
use qed_model::ir::{Expr, Model, Parameter};
use qed_model::target::{Idiom, ValueKind};

mod events;
mod expressions;
mod items;
mod queries;
mod syntax;

use syntax::{
    DERIVE, Item, assign, chain, comment, enumeration, function, line, lines, method_chain,
    verbatim, wrapped,
};

pub struct RustNoStd;

impl Cartridge for RustNoStd {
    fn id(&self) -> &'static str {
        "rust-no-std"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["embedded", "wasm"]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let core = Core::new(input.model)?;
        out.emit("Cargo.toml", core.cargo_toml())?;
        out.emit(".gitignore", "/target\n/Cargo.lock\n")?;
        out.emit("src/lib.rs", core.lib_rs()?)?;
        Ok(())
    }
}

/// Longest line rustfmt allows by default.
const WIDTH: usize = 100;

/// Names the generated code declares itself.
const LOCALS: &[&str] = &["next", "self"];

/// The crate name of a model's core: `pump-model` (`pump_model` in code).
pub fn crate_name(model: &Model) -> String {
    format!("{}-model", snake(&model.name).replace('_', "-"))
}

/// The type that stores a range: the first type of `model/targets/rust.tuml`
/// that holds it. The bounded view keeps ranges within 32 bits, and the
/// target gate proves there is then always one (`choose_total`).
pub fn storage(r: &Range) -> &'static StorageType {
    targets::choose(targets::rust(), r).expect("the Rust target holds every 32-bit range")
}

/// The name of the type that stores a range (`u8`, `i16`, ...).
pub fn int_type(r: &Range) -> &'static str {
    &storage(r).name
}

/// A local name that does not hide the generated code's own names.
fn local(name: &str) -> String {
    let n = ident(&snake(name));
    if LOCALS.contains(&n.as_str()) {
        format!("{n}_value")
    } else {
        n
    }
}

/// The Rust type of a kind.
pub fn rust_type(model: &Model, k: &Kind) -> String {
    match k {
        Kind::IntKind { range: r } => int_type(r).to_string(),
        Kind::BoolKind => qed_cartridge_api::rust::value_type(ValueKind::TruthValues),
        Kind::EnumKind { enumeration: e } => pascal(
            model
                .enums
                .iter()
                .find(|x| x.id == *e)
                .map_or(e.as_str(), |x| x.name.as_str()),
        ),
    }
}

/// The type of a stored value: `List<T, N>` for a list.
pub fn value_type(model: &Model, v: &bounded::Value<'_>) -> String {
    match v.capacity {
        Some(n) => format!("List<{}, {n}>", rust_type(model, &v.kind)),
        None => rust_type(model, &v.kind),
    }
}

/// Type names in the crate: the class, its state enumeration, the model's
/// enumerations and `Refusal`.
pub fn state_type(c: &BoundedClass<'_>) -> Option<String> {
    c.machine
        .map(|m| format!("{}{}", pascal(&c.class.name), pascal(&m.name)))
}

/// Expression precedence, as Rust parses it.
const OR: u8 = 1;
const AND: u8 = 2;
const CMP: u8 = 3;
const ADD: u8 = 4;
const MUL: u8 = 5;
const UNARY: u8 = 6;
const ATOM: u8 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ty {
    Int,
    Bool,
    Enum(String),
}

fn ty(k: &Kind) -> Ty {
    match k {
        Kind::IntKind { .. } => Ty::Int,
        Kind::BoolKind => Ty::Bool,
        Kind::EnumKind { enumeration: e } => Ty::Enum(e.clone()),
    }
}

pub struct Core<'a> {
    model: &'a Model,
    classes: Vec<BoundedClass<'a>>,
    /// The operations the model calls: the methods of `Library`.
    bridges: Vec<bounded::Bridge<'a>>,
    /// The elements of the quantifiers being written, innermost last.
    scope: RefCell<Vec<(String, Ty)>>,
    /// Functions of values computed in rounds, by name, in order.
    helpers: RefCell<Vec<(String, String)>>,
    /// What each event does (`model/transformations/procedures.tuml`).
    machines: Vec<Machine>,
    /// The queries of the model (step 24): methods giving iterators.
    queries: Vec<bounded::BoundedQuery<'a>>,
}

impl<'a> Core<'a> {
    pub fn new(model: &'a Model) -> Result<Core<'a>, CartridgeError> {
        let classes = bounded::classes(model, targets::rust())?;
        let bridges = bounded::bridges(model, targets::rust())?;
        let machines = procedure::procedures(model, targets::rust())?.machines;
        let queries = bounded::queries(model, targets::rust())?;
        let core = Core {
            model,
            classes,
            bridges,
            scope: RefCell::new(Vec::new()),
            helpers: RefCell::new(Vec::new()),
            machines,
            queries,
        };
        core.check_unique()?;
        Ok(core)
    }

    pub fn classes(&self) -> &[BoundedClass<'a>] {
        &self.classes
    }

    /// Every branch of the procedures of a class's events.
    fn branches(&self, c: &BoundedClass<'_>) -> impl Iterator<Item = &Branch> {
        self.machines
            .iter()
            .filter(move |m| m.class == c.class.id)
            .flat_map(|m| m.procedures.iter().flat_map(|p| p.branches.iter()))
    }

    fn check_unique(&self) -> Result<(), CartridgeError> {
        let mut types = BTreeSet::from(["Refusal".to_string()]);
        let mut add = |name: String, element: &str| {
            if types.insert(name.clone()) {
                Ok(())
            } else {
                Err(unsupported(
                    element,
                    format!(
                        "the generated Rust type `{name}` is declared twice; rename an element"
                    ),
                ))
            }
        };
        for e in &self.model.enums {
            add(pascal(&e.name), &e.id)?;
        }
        if let Some(b) = self.bridges.iter().find(|b| b.op.cases.is_empty()) {
            add("Library".to_string(), &b.op.id)?;
        }
        for c in &self.classes {
            add(pascal(&c.class.name), &c.class.id)?;
            if let Some(t) = state_type(c) {
                add(t, &c.class.id)?;
            }
            // Methods: getters, events and the generated ones.
            let mut methods = BTreeSet::from(["new", "rules_hold", "commit"].map(String::from));
            let mut method = |name: String, element: &str| {
                if methods.insert(name.clone()) {
                    Ok(())
                } else {
                    Err(unsupported(
                        element,
                        format!(
                            "the generated method `{name}` is declared twice; rename an element"
                        ),
                    ))
                }
            };
            for v in &c.values {
                method(ident(&snake(&v.attr.name)), &v.attr.id)?;
            }
            if let Some(m) = c.machine {
                method(ident(&snake(&m.name)), &m.id)?;
            }
            for e in &c.events {
                method(ident(&snake(&e.name)), &e.transitions[0].id)?;
            }
        }
        Ok(())
    }

    pub fn cargo_toml(&self) -> String {
        format!(
            "# @generated by qed cartridge `rust-no-std` from the model `{}`, version {}.\n\
             # Do not edit: change the model, then run `qed gen`.\n\
             [package]\n\
             name = \"{}\"\n\
             version = \"{}.0.0\"\n\
             edition = \"2024\"\n\
             publish = false\n\
             \n\
             # A project of its own, outside any enclosing workspace.\n\
             [workspace]\n",
            self.model.name,
            self.model.version,
            crate_name(self.model),
            self.model.version
        )
    }

    fn enum_literal(&self, id: &str) -> Option<String> {
        let e = self
            .model
            .enums
            .iter()
            .find(|e| e.literals.iter().any(|l| l.id == id))?;
        let l = e.literals.iter().find(|l| l.id == id)?;
        Some(format!("{}::{}", pascal(&e.name), pascal(&l.name)))
    }

    fn state_literal(&self, c: &BoundedClass<'_>, id: &str) -> String {
        format!("{}::{}", state_type(c).unwrap(), pascal(c.state_name(id)))
    }

    /// The items of a class: its states, its structure and its `impl`.
    fn class(&self, c: &BoundedClass<'_>) -> Result<Vec<Item>, CartridgeError> {
        let name = pascal(&c.class.name);
        let mut items = vec![Item::Blank];
        if let Some(m) = c.machine {
            items.push(enumeration(
                format!(
                    "{}\n\nModel element `{}`.",
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of {} {}.", m.name, c.class.name)),
                    m.id
                ),
                state_type(c).unwrap(),
                m.states
                    .iter()
                    .map(|st| (st.description.clone(), pascal(&st.name)))
                    .collect(),
            ));
            items.push(Item::Blank);
        }
        // Each field with its model element, for `qed trace`; the
        // comments aligned, as rustfmt does.
        let mut fields: Vec<(String, &str)> = c
            .values
            .iter()
            .map(|v| {
                (
                    format!(
                        "{}: {},",
                        ident(&snake(&v.attr.name)),
                        value_type(self.model, v)
                    ),
                    v.attr.id.as_str(),
                )
            })
            .collect();
        if let Some(m) = c.machine {
            fields.push((
                format!("{}: {},", ident(&snake(&m.name)), state_type(c).unwrap()),
                m.id.as_str(),
            ));
        }
        let width = fields.iter().map(|(f, _)| f.len()).max().unwrap_or(0);
        items.push(Item::StructItem {
            documentation: Some(format!(
                "{}\n\nModel element `{}`. Its values change only through its events.",
                c.class
                    .description
                    .clone()
                    .unwrap_or_else(|| format!("A {}.", c.class.name)),
                c.class.id
            )),
            attributes: vec![DERIVE.into()],
            name: name.clone(),
            fields: fields
                .into_iter()
                .map(|(f, id)| syntax::Field {
                    declaration: format!("{f:width$}"),
                    note: Some(id.to_string()),
                })
                .collect(),
        });
        items.push(Item::Blank);

        let mut members = Vec::new();
        // new
        let var = local(&c.class.name);
        let mut body = format!("let {var} = {name} {{\n");
        for v in &c.values {
            body.push_str(&format!(
                "    {}: {},\n",
                ident(&snake(&v.attr.name)),
                self.initial(v)?
            ));
        }
        if let Some(m) = c.machine {
            body.push_str(&format!(
                "    {}: {},\n",
                ident(&snake(&m.name)),
                self.state_literal(c, &m.initial)
            ));
        }
        body.push_str("};");
        let mut body = vec![line(body)];
        body.extend(chain(
            vec![(
                vec![format!("{var}.rules_hold()")],
                vec![line(format!("Ok({var})"))],
            )],
            Some(vec![line(format!(
                "Err(Refusal::{})",
                refusal_name(Outcome::RuleBroken)
            ))]),
        ));
        members.push(function(
            Some(format!(
                "A new {} with its initial values{}.\n\n# Errors\n\n`Refusal::{}` if the initial values break a rule.",
                c.class.name,
                if c.machine.is_some() {
                    ", in its initial state"
                } else {
                    ""
                },
                refusal_name(Outcome::RuleBroken)
            )),
            &[],
            "pub fn new",
            Vec::new(),
            Some("Result<Self, Refusal>".into()),
            body,
        ));

        // getters
        for v in &c.values {
            let mut text =
                v.attr.description.clone().unwrap_or_else(|| {
                    format!("The {} of the {}.", words(&v.attr.name), c.class.name)
                });
            match (&v.kind, v.capacity) {
                (Kind::IntKind { range: r }, None) => text.push_str(&format!(
                    "\n\nFrom {} to {}.",
                    words_num(r.min),
                    words_num(r.max)
                )),
                (Kind::IntKind { range: r }, Some(n)) => text.push_str(&format!(
                    "\n\nAt most {n} values, each from {} to {}.",
                    words_num(r.min),
                    words_num(r.max)
                )),
                (_, Some(n)) => text.push_str(&format!("\n\nAt most {n} values.")),
                _ => {}
            }
            text.push_str(&format!("\n\nModel element `{}`.", v.attr.id));
            let f = ident(&snake(&v.attr.name));
            members.push(Item::Blank);
            members.push(if v.capacity.is_some() {
                function(
                    Some(text),
                    &["#[must_use]"],
                    format!("pub fn {f}"),
                    vec!["&self".into()],
                    Some(format!("&[{}]", rust_type(self.model, &v.kind))),
                    vec![line(format!("self.{f}.as_slice()"))],
                )
            } else {
                function(
                    Some(text),
                    &["#[must_use]"],
                    format!("pub fn {f}"),
                    vec!["&self".into()],
                    Some(rust_type(self.model, &v.kind)),
                    vec![line(format!("self.{f}"))],
                )
            });
        }
        if let Some(m) = c.machine {
            let f = ident(&snake(&m.name));
            members.push(Item::Blank);
            members.push(function(
                Some(format!(
                    "The current state of `{}`.\n\nModel element `{}`.",
                    m.name, m.id
                )),
                &["#[must_use]"],
                format!("pub fn {f}"),
                vec!["&self".into()],
                Some(state_type(c).unwrap()),
                vec![line(format!("self.{f}"))],
            ));
        }

        members.extend(self.rules_hold(c)?);
        let procedures = self
            .machines
            .iter()
            .find(|m| m.class == c.class.id)
            .map_or(&[][..], |m| &m.procedures[..]);
        for (e, p) in c.events.iter().zip(procedures) {
            members.extend(self.event(c, e, p)?);
        }
        for q in self.queries.iter().filter(|q| q.class == c.class.id) {
            members.extend(self.query(c, q)?);
        }
        if !c.events.is_empty() {
            members.push(Item::Blank);
            members.push(function(
                Some(
                    "Keep the result of an event if the ranges and rules hold on it.\nBy reference whatever the state's size: a state with lists is too\nlarge to copy, one of a few bytes would be passed by value."
                        .into(),
                ),
                &["#[allow(clippy::trivially_copy_pass_by_ref)]"],
                "fn commit",
                vec!["&mut self".into(), "next: &Self".into()],
                Some("Result<(), Refusal>".into()),
                chain(
                    vec![(
                        vec!["next.rules_hold()".into()],
                        vec![line("*self = *next;"), line("Ok(())")],
                    )],
                    Some(vec![line(format!(
                        "Err(Refusal::{})",
                        refusal_name(Outcome::RuleBroken)
                    ))]),
                ),
            ));
        }
        items.push(Item::ImplBlock {
            generics: None,
            trait_name: None,
            target: name,
            bounds: Vec::new(),
            items: members,
        });
        Ok(items)
    }

    fn initial(&self, v: &bounded::Value<'_>) -> Result<String, CartridgeError> {
        if v.capacity.is_some() {
            // A list starts empty; the unused elements hold a value of the type.
            let fill = match &v.kind {
                Kind::IntKind { .. } => "0".to_string(),
                Kind::BoolKind => "false".to_string(),
                Kind::EnumKind { enumeration } => self
                    .model
                    .enums
                    .iter()
                    .find(|e| e.id == *enumeration)
                    .and_then(|e| e.literals.first())
                    .and_then(|l| self.enum_literal(&l.id))
                    .ok_or_else(|| unsupported(&v.attr.id, "an enumeration without values"))?,
            };
            return Ok(format!("List::new({fill})"));
        }
        let Some(initial) = v.initial else {
            return Err(unsupported(&v.attr.id, "a value without an initial value"));
        };
        Ok(match (initial, &v.kind) {
            (Expr::IntLit { value }, Kind::IntKind { .. }) => int(*value),
            (Expr::BoolLit { value }, Kind::BoolKind) => value.to_string(),
            (Expr::EnumLit { literal }, Kind::EnumKind { .. }) => self
                .enum_literal(literal)
                .ok_or_else(|| unsupported(&v.attr.id, "unknown initial value"))?,
            _ => {
                return Err(unsupported(
                    &v.attr.id,
                    "the initial value does not match the type",
                ));
            }
        })
    }

    /// `let rate = i32::from(self.rate);` for each integer attribute read.
    fn bindings(&self, c: &BoundedClass<'_>, exprs: &[&Value], obj: &str) -> String {
        let mut s = String::new();
        for v in &c.values {
            let Kind::IntKind { range: r } = &v.kind else {
                continue;
            };
            if v.capacity.is_some() || !exprs.iter().any(|e| reads(e, &v.attr.id)) {
                continue;
            }
            let field = format!("{obj}.{}", ident(&snake(&v.attr.name)));
            let read = if int_type(r) == "i32" {
                field
            } else {
                format!("i32::from({field})")
            };
            s.push_str(&format!("        let {} = {read};\n", local(&v.attr.name)));
        }
        s
    }
}

/// Whether an expression reads an attribute.
fn reads(e: &Value, attr: &str) -> bool {
    procedure::any(e, &|x| match x {
        Value::Field { attribute: a }
        | Value::Count { list: a }
        | Value::Total { list: a }
        | Value::Pick { list: a, .. } => a == attr,
        Value::Exists { list, .. } | Value::ForAll { list, .. } => list == attr,
        _ => false,
    })
}

/// Top-level `&&`-separated parts of a condition (outside parentheses).
fn and_parts(cond: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, ch) in cond.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ' ' if depth == 0 && cond[i..].starts_with(" && ") => {
                parts.push(&cond[start..i]);
                start = i + 4;
            }
            _ => {}
        }
    }
    parts.push(&cond[start..]);
    parts
}

/// `if cond {` / `} else if cond {`, as rustfmt lays it out: on one line if
/// it fits, otherwise one `&&` operand per line and the brace on its own.
fn branch(first: bool, cond: &str) -> String {
    let open = if first {
        "        if "
    } else {
        "        } else if "
    };
    let one = format!("{open}{cond} {{\n");
    if one.len() - 1 <= WIDTH {
        return one;
    }
    let parts = and_parts(cond);
    let mut s = format!("{open}{}\n", parts[0]);
    for p in &parts[1..] {
        s.push_str(&format!("            && {p}\n"));
    }
    s.push_str("        {\n");
    s
}

/// `prefix value suffix` at `indent`, breaking after `=` as rustfmt does
/// when the line is too long.
/// A comparison of a value with a number, as an inclusive bound: `(true,
/// k)` for a lower bound (`x >= k`), `(false, k)` for an upper one.
fn bound_of(e: &Value) -> Option<(&Value, bool, i64)> {
    let Value::Binary {
        operator: op,
        left: lhs,
        right: rhs,
    } = e
    else {
        return None;
    };
    let (x, op, k) = match (lhs.as_ref(), rhs.as_ref()) {
        (x, Value::Constant { value }) if !matches!(x, Value::Constant { .. }) => {
            (x, op.clone(), *value)
        }
        (Value::Constant { value }, x) => {
            let flipped = match op {
                Operator::Lt => Operator::Gt,
                Operator::Le => Operator::Ge,
                Operator::Gt => Operator::Lt,
                Operator::Ge => Operator::Le,
                other => other.clone(),
            };
            (x, flipped, *value)
        }
        _ => return None,
    };
    match op {
        Operator::Ge => Some((x, true, k)),
        Operator::Gt => Some((x, true, k.checked_add(1)?)),
        Operator::Le => Some((x, false, k)),
        Operator::Lt => Some((x, false, k.checked_sub(1)?)),
        _ => None,
    }
}

/// `x >= a && x <= b` (inside) or `x < a || x > b` (outside), in any order:
/// the value and the inclusive range, which clippy asks to write with
/// `contains`.
fn range_test<'e>(
    op: &Operator,
    l: &'e Value,
    r: &'e Value,
) -> Option<(bool, &'e Value, i64, i64)> {
    let (x, xl, a) = bound_of(l)?;
    let (y, yl, b) = bound_of(r)?;
    if x != y || xl == yl {
        return None;
    }
    let (lo, hi) = if xl { (a, b) } else { (b, a) };
    match op {
        // Both bounds hold.
        Operator::And => Some((true, x, lo, hi)),
        // Below one bound or above the other: outside `lo + 1 ..= hi - 1`
        // read from the negated bounds.
        Operator::Or => {
            // `x < a || x > b`: `x <= a - 1` is an upper bound `a - 1`, so
            // the excluded range is `a ..= b`.
            let (below, above) = if xl { (b, a) } else { (a, b) };
            // `below` is the upper bound of the low side, `above` the lower
            // bound of the high side.
            Some((false, x, below.checked_add(1)?, above.checked_sub(1)?))
        }
        _ => None,
    }
}

fn statement(indent: usize, prefix: &str, value: &str, suffix: &str) -> String {
    let pad = " ".repeat(indent);
    let one = format!("{pad}{prefix}{value}{suffix}");
    // A value laid out on several lines (a chain) starts on the first.
    if one.lines().next().is_some_and(|l| l.len() <= WIDTH) && value.contains('\n')
        || one.len() <= WIDTH
    {
        return format!("{one}\n");
    }
    format!("{pad}{}\n{pad}    {value}{suffix}\n", prefix.trim_end())
}

/// A function signature, one parameter per line when it does not fit.
fn signature(indent: usize, head: &str, params: &[String], ret: &str) -> String {
    signature_end(indent, head, params, ret, " {")
}

/// A signature ending with `end`: ` {` for a body, `;` for a declaration.
fn signature_end(indent: usize, head: &str, params: &[String], ret: &str, end: &str) -> String {
    let pad = " ".repeat(indent);
    let one = format!("{pad}{head}({}){ret}{end}", params.join(", "));
    if one.len() <= WIDTH {
        return format!("{one}\n");
    }
    let mut s = format!("{pad}{head}(\n");
    for p in params {
        s.push_str(&format!("{pad}    {p},\n"));
    }
    s.push_str(&format!("{pad}){ret}{end}\n"));
    s
}

/// The outcomes an event can be refused with, in the order of the target.
pub fn refusals() -> Vec<&'static Status> {
    targets::rust()
        .statuses
        .iter()
        .filter(|s| !matches!(s.meaning, Outcome::Ok | Outcome::InvalidArgument))
        .collect()
}

/// `enum Refusal`, from the statuses of `model/targets/rust.tuml`.
fn refusal() -> Item {
    enumeration(
        "Why an event did not happen. The object is then unchanged.".into(),
        "Refusal",
        refusals()
            .into_iter()
            .map(|st| (Some(st.description.clone()), st.name.clone()))
            .collect(),
    )
}

/// The name of a refusal (`OutOfRange`).
pub fn refusal_name(outcome: Outcome) -> &'static str {
    &targets::status(targets::rust(), outcome).name
}

pub use bounded::words as model_words;

/// The parameters of an event, for other cartridges (the component wrapper).
pub fn param_local(p: &Parameter) -> String {
    local(&p.name)
}
