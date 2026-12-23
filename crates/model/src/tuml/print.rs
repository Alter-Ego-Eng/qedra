//! Canonical printer: the one `.tuml` spelling of an IR model.
//! Order: header, enumerations, then each class followed by its rules and its
//! state machine, then associations. Parentheses only where precedence needs them.

use std::fmt;

use super::names::{last_segment, words};
use crate::ir::{
    AssociationEnd, AttrKind, Attribute, BinaryOp, Case, Class, CodeKind, Expr, Invariant, ListOp,
    Model, Multiplicity, Operation, Parameter, PrimType, Query, Range, Requirement, State,
    StateMachine, Transition, TypeRef, UnaryOp,
};

mod inventory;
pub use inventory::*;

mod conditions;
mod formulas;
pub use conditions::*;

mod instances;
mod preferences;
use instances::instance_block;
use preferences::preference_block;

/// The IR holds something the language cannot spell (e.g. a multiplicity of 2..5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintError {
    pub element: String,
    pub message: String,
}

impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.element, self.message)
    }
}

impl std::error::Error for PrintError {}

type Result<T> = std::result::Result<T, PrintError>;

fn err<T>(element: &str, message: impl Into<String>) -> Result<T> {
    Err(PrintError {
        element: element.to_string(),
        message: message.into(),
    })
}

/// "a" or "an", decided from spelling only (deterministic): "an" before a vowel,
/// except before a "you" or "w" sound spelled U+consonant+vowel (Unary, Unit,
/// User), "Eu" (Euro) or "One".
pub fn article(name: &str, capital: bool) -> &'static str {
    let l: Vec<char> = name.chars().map(|c| c.to_ascii_lowercase()).collect();
    let vowel = |c: Option<&char>| matches!(c, Some('a' | 'e' | 'i' | 'o' | 'u'));
    let an = match l.first() {
        Some('a' | 'i') => true,
        Some('e') => l.get(1) != Some(&'u'),
        Some('o') => !l.starts_with(&['o', 'n', 'e']),
        Some('u') => !(!vowel(l.get(1)) && l.get(1).is_some() && vowel(l.get(2))),
        _ => false,
    };
    match (an, capital) {
        (true, true) => "An",
        (false, true) => "A",
        (true, false) => "an",
        (false, false) => "a",
    }
}

/// How much of each description to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// No descriptions: the structure only.
    Structure,
    /// The first sentence (or first line) of each description.
    Summary,
    /// Descriptions in full. This is the canonical form.
    Full,
}

pub fn print(model: &Model) -> Result<String> {
    print_with(model, Detail::Full)
}

/// One instance as the language writes it (`The Room Galley has: …`), for a
/// patch that replaces it.
pub fn instance_text(i: &crate::ir::Instance) -> Result<String> {
    instance_block(i, Detail::Full)
}

/// The first sentence of a description, or its first line if shorter.
pub fn summary(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let line = line.trim_start_matches('#').trim();
    match line.find(". ") {
        Some(i) => line[..=i].to_string(),
        None => line.to_string(),
    }
}

/// Description lines, each prefixed with `indent` and `> `.
fn desc(out: &mut String, text: &Option<String>, indent: &str, detail: Detail) {
    let Some(text) = text else { return };
    let text = match detail {
        Detail::Structure => return,
        Detail::Summary => summary(text),
        Detail::Full => text.clone(),
    };
    for line in text.lines() {
        if line.is_empty() {
            out.push_str(&format!("{indent}>\n"));
        } else {
            out.push_str(&format!("{indent}> {line}\n"));
        }
    }
}

/// `Model NAME, version N[, uses A, B and C and the libraries X and Y].`
pub fn header(model: &Model) -> String {
    fn list(items: &[String]) -> String {
        match items {
            [] => String::new(),
            [one] => one.clone(),
            [init @ .., last] => format!("{} and {last}", init.join(", ")),
        }
    }
    let mut s = format!("Model {}, version {}", model.name, model.version);
    if !model.uses.is_empty() || !model.libraries.is_empty() {
        s.push_str(", uses ");
        // `uses A, B and the library X`: one "and", before the libraries.
        if model.libraries.is_empty() {
            s.push_str(&list(&model.uses));
        } else {
            s.push_str(&model.uses.join(", "));
        }
        if !model.libraries.is_empty() {
            if !model.uses.is_empty() {
                s.push_str(" and ");
            }
            s.push_str(if model.libraries.len() == 1 {
                "the library "
            } else {
                "the libraries "
            });
            s.push_str(&list(&model.libraries));
        }
    }
    s.push('.');
    s
}

/// `A Basket is defined in code.`, `Operation place order is defined in
/// code.`, or the symbol in quotes when it is not a valid name.
pub fn code_line(d: &crate::ir::CodeElement) -> String {
    use super::resolve::code_words;
    match d.kind {
        crate::ir::CodeKind::Type => {
            let plain = d.code.starts_with(|c: char| c.is_ascii_uppercase())
                && d.code.chars().all(|c| c.is_ascii_alphanumeric());
            let name = if plain {
                d.code.clone()
            } else {
                format!("\"{}\"", d.code)
            };
            let first = d
                .code
                .trim_start_matches(|c: char| !c.is_ascii_alphabetic());
            let place = d.model.as_deref().unwrap_or("code");
            format!("{} {name} is defined in {place}.", article(first, true))
        }
        crate::ir::CodeKind::Operation => match code_words(&d.code) {
            Some(w) => format!("Operation {} is defined in code.", w.join(" ")),
            None => format!("Operation \"{}\" is defined in code.", d.code),
        },
    }
}

pub fn print_with(model: &Model, detail: Detail) -> Result<String> {
    let mut head = format!("{}\n", header(model));
    desc(&mut head, &model.description, "", detail);
    let mut blocks: Vec<String> = vec![head];
    for d in &model.declared {
        let mut s = format!("{}\n", code_line(d));
        desc(&mut s, &d.description, "", detail);
        blocks.push(s);
    }
    for e in &model.enums {
        let long =
            detail != Detail::Structure && e.literals.iter().any(|l| l.description.is_some());
        let mut s;
        if long {
            s = format!("{} {} is one of:\n", article(&e.name, true), e.name);
            desc(&mut s, &e.description, "", detail);
            for l in &e.literals {
                s.push_str(&format!("  - {}\n", value_name(l)));
                desc(&mut s, &l.description, "    ", detail);
            }
        } else {
            let lits: Vec<String> = e.literals.iter().map(value_name).collect();
            s = format!(
                "{} {} is one of: {}.\n",
                article(&e.name, true),
                e.name,
                lits.join(", ")
            );
            desc(&mut s, &e.description, "", detail);
        }
        blocks.push(s);
    }
    // Library operations before the classes; an operation of a class right
    // after its class (step 35d).
    for o in model.operations.iter().filter(|o| o.context.is_none()) {
        blocks.push(operation_block(o, detail)?);
    }
    for c in &model.classes {
        blocks.push(class(c, detail)?);
        for o in &model.operations {
            if o.context.as_ref() == Some(&c.id) {
                blocks.push(operation_block(o, detail)?);
            }
        }
        for d in &c.derived {
            let mut s = format!("{}\n", derived_line(c, d)?);
            desc(&mut s, &d.description, "", detail);
            blocks.push(s);
        }
        for inv in &c.invariants {
            let mut s = format!(
                "{}\n  {}.\n",
                rule_head(c, inv),
                condition(&inv.id, &inv.expr)?
            );
            desc(&mut s, &inv.description, "", detail);
            blocks.push(s);
        }
        if let Some(sm) = &c.statemachine {
            blocks.push(statemachine(c, sm, detail)?);
        }
    }
    for a in &model.associations {
        let mut s = format!("Association {}:\n", a.name);
        desc(&mut s, &a.description, "", detail);
        for end in &a.ends {
            s.push_str(&format!("  - {}\n", end_line(end)?));
            desc(&mut s, &end.description, "    ", detail);
        }
        for r in &a.readings {
            let end = |id: &str| words(id.rsplit('.').next().unwrap_or(id));
            s.push_str(&format!(
                "  - the {} {} the {}\n",
                end(&r.subject),
                r.verb,
                end(&r.object)
            ));
        }
        blocks.push(s);
    }
    for q in &model.queries {
        let mut s = format!("{}\n", query_text(q)?);
        desc(&mut s, &q.description, "", detail);
        blocks.push(s);
    }
    for r in &model.requirements {
        let mut s = format!("{}\n", requirement_head(r));
        desc(&mut s, &r.description, "", detail);
        for id in &r.satisfied_by {
            s.push_str(&format!("  - {}\n", trace_item(model, r, id)?));
        }
        blocks.push(s);
    }
    for p in &model.preferences {
        blocks.push(preference_block(p, detail)?);
    }
    for i in &model.instances {
        blocks.push(instance_block(i, detail)?);
    }
    Ok(blocks.join("\n"))
}

/// An operation: people and LLMs read it by its contract; its body, proved
/// to meet it, only at the full level.
fn operation_block(o: &Operation, detail: Detail) -> Result<String> {
    let mut s = if detail == Detail::Full && !o.cases.is_empty() {
        format!("{}\n", operation_head(o, ":"))
    } else {
        format!("{}\n", operation_line(o))
    };
    desc(&mut s, &o.description, "", detail);
    if detail == Detail::Full {
        for c in &o.cases {
            s.push_str(&format!("  - {}\n", case_text(o, c)?));
        }
    }
    Ok(s)
}

/// `Requirement "NAME" [for a CLASS][, refining "P" and "Q"]` then `:` when
/// elements meet it, `.` when none does yet.
pub fn requirement_head(r: &Requirement) -> String {
    let mut s = format!("Requirement \"{}\"", r.name);
    if let Some(c) = &r.context {
        s.push_str(&format!(" for {} {c}", article(c, false)));
    }
    if !r.refines.is_empty() {
        let names: Vec<String> = r
            .refines
            .iter()
            .map(|p| format!("\"{}\"", p.strip_prefix("requirement.").unwrap_or(p)))
            .collect();
        s.push_str(&format!(", refining {}", names.join(" and ")));
    }
    s.push(if r.satisfied_by.is_empty() { '.' } else { ':' });
    s
}

/// An element that meets a requirement, as the requirement names it.
pub fn trace_item(model: &Model, r: &Requirement, id: &str) -> Result<String> {
    if model.classes.iter().any(|c| c.id == id)
        || model.enums.iter().any(|e| e.id == id)
        || model.associations.iter().any(|a| a.id == id)
    {
        return Ok(id.to_string());
    }
    if let Some(o) = model.operations.iter().find(|o| o.id == id) {
        return Ok(format!("operation {}", words(&o.name)));
    }
    if let Some(d) = model
        .declared
        .iter()
        .find(|d| d.id == id && d.kind == CodeKind::Operation)
    {
        return Ok(format!("operation {}", words(&d.name)));
    }
    if let Some(q) = model.queries.iter().find(|q| q.id == id) {
        return Ok(format!("query {}", words(&q.name)));
    }
    if let Some(c) = r
        .context
        .as_ref()
        .and_then(|n| model.classes.iter().find(|c| &c.name == n))
    {
        if let Some(i) = c.invariants.iter().find(|i| i.id == id) {
            return Ok(format!("Rule \"{}\"", words(&i.name)));
        }
        if let Some(sm) = &c.statemachine {
            if sm.id == id {
                return Ok(format!("State machine {}", sm.name));
            }
            if let Some(st) = sm.states.iter().find(|x| x.id == id) {
                return Ok(format!("state {}", st.name));
            }
            if let Some(t) = sm.transitions.iter().find(|t| t.id == id) {
                return Ok(format!(
                    "on {}, {} becomes {}",
                    words(&t.event.name),
                    last_segment(&t.source),
                    last_segment(&t.target)
                ));
            }
        }
        // Inherited attributes are named from the class too.
        let mut cur = Some(c);
        while let Some(k) = cur {
            if let Some(a) = k.attrs.iter().find(|a| a.id == id) {
                return Ok(format!("the {}", words(&a.name)));
            }
            cur = k
                .superclass
                .as_ref()
                .and_then(|s| model.classes.iter().find(|x| &x.name == s));
        }
    }
    err(
        &r.id,
        format!("\"{id}\" is not an element this requirement can name"),
    )
}

/// A query as written: its head, then its result on the next line.
pub fn query_text(q: &Query) -> Result<String> {
    let mut s = format!("Query {}", words(&q.name));
    if let Some(c) = &q.context {
        s.push_str(&format!(" for {} {c}", article(c, false)));
    }
    if !q.params.is_empty() {
        let ps: Vec<String> = q
            .params
            .iter()
            .map(|p| format!("{} ({})", words(&p.name), param_type(p)))
            .collect();
        s.push_str(&format!(" with {}", ps.join(" and ")));
    }
    s.push_str(":\n  ");
    if let Some(p) = &q.projection {
        let distinct = if q.distinct { "distinct " } else { "" };
        s.push_str(&format!("the {distinct}{} of ", words(last_segment(p))));
    }
    match (&q.selects, &q.element, &q.list) {
        (Some(c), _, _) => {
            s.push_str(&format!("each {c}"));
            if let Some(e) = &q.follows {
                s.push_str(&format!(
                    " reachable through the {}",
                    words(last_segment(e))
                ));
            }
        }
        (None, Some(e), Some(l)) => {
            s.push_str(&format!(
                "each {} of the {}",
                words(e),
                words(last_segment(l))
            ));
        }
        _ => return err(&q.id, "a query selects a class or the elements of a list"),
    }
    if let Some(c) = &q.condition {
        s.push_str(&format!(" such that {}", condition(&q.id, c)?));
    }
    if let Some(o) = &q.ordering {
        let key = match (&o.key, &q.element) {
            (Some(k), _) => words(last_segment(k)),
            (None, Some(e)) => words(e),
            (None, None) => return err(&q.id, "an ordering of stored objects needs a key"),
        };
        s.push_str(&format!(", ordered by the {key}"));
        if o.descending {
            s.push_str(", highest first");
        }
    }
    s.push('.');
    Ok(s)
}

fn class(c: &Class, detail: Detail) -> Result<String> {
    let mut s = class_head(c)?;
    s.push('\n');
    desc(&mut s, &c.description, "", detail);
    for a in &c.attrs {
        s.push_str(&format!("  - {}\n", attribute_line(a)?));
        desc(&mut s, &a.description, "    ", detail);
    }
    Ok(s)
}

/// The head line of a class, e.g. `An Order has:` or `An Expr is abstract.`
fn class_head(c: &Class) -> Result<String> {
    let mut s = format!("{} {} ", article(&c.name, true), c.name);
    if !c.synonyms.is_empty() {
        s = format!(
            "{}, also called {}, ",
            s.trim_end(),
            c.synonyms.join(" or ")
        );
    }
    match (&c.superclass, c.r#abstract) {
        (None, false) => {
            s.push_str(if c.attrs.is_empty() {
                "has no attributes."
            } else {
                "has:"
            });
        }
        (None, true) => s.push_str("is abstract"),
        (Some(sup), false) => s.push_str(&format!("is {} kind of {sup}", article("kind", false))),
        (Some(sup), true) => s.push_str(&format!("is an abstract kind of {sup}")),
    }
    if c.superclass.is_some() || c.r#abstract {
        s.push_str(if c.attrs.is_empty() { "." } else { " and has:" });
    }
    Ok(s)
}

/// `The excess of a Pump is the delivered minus 100.`
fn derived_line(c: &Class, d: &crate::ir::Derived) -> Result<String> {
    Ok(format!(
        "The {} of {} {} is {}.",
        words(&d.name),
        article(&c.name, false),
        c.name,
        value(&d.id, &d.value, 0)?
    ))
}

fn rule_head(c: &Class, inv: &Invariant) -> String {
    let with = if inv.params.is_empty() {
        String::new()
    } else {
        let ps: Vec<String> = inv
            .params
            .iter()
            .map(|p| format!("{} ({})", words(&p.name), param_type(p)))
            .collect();
        format!(" with {}", ps.join(" and "))
    };
    format!(
        "Rule \"{}\" for {} {}{with}:",
        words(&inv.name),
        article(&c.name, false),
        c.name
    )
}

/// A rule's condition as the language spells it.
pub fn rule_condition(inv: &Invariant) -> Result<String> {
    condition(&inv.id, &inv.expr)
}

/// An attribute line without its dash, e.g. `item count: integer`.
fn attribute_line(a: &Attribute) -> Result<String> {
    let mut s = words(&a.name);
    if !a.synonyms.is_empty() {
        let others: Vec<String> = a.synonyms.iter().map(|n| words(n)).collect();
        s.push_str(&format!(", also called {}", others.join(" or ")));
    }
    s.push_str(&format!(": {}", attr_type(a)?));
    if let Some(v) = &a.initial {
        s.push_str(&format!(", initially {}", value(&a.id, v, 0)?));
    }
    Ok(s)
}

/// A range in counts of `10^-decimals`, as written (` from 0.6 to 30`,
/// ` from negative 40 to 125` with none).
fn range_text_with(r: &Option<Range>, decimals: u32) -> String {
    let bound = |v: i64| {
        let t = crate::decimals::text(v.abs(), decimals);
        if v < 0 { format!("negative {t}") } else { t }
    };
    match r {
        Some(r) => format!(" from {} to {}", bound(r.min), bound(r.max)),
        None => String::new(),
    }
}

fn mult(element: &str, m: &Multiplicity) -> Result<String> {
    Ok(match (m.lower, m.upper) {
        (1, Some(1)) => String::new(),
        (0, Some(1)) => "optional ".into(),
        (0, None) => "list of ".into(),
        (0, Some(n)) if n >= 2 => format!("list of at most {n} "),
        (1, None) => "one or more ".into(),
        _ => {
            return err(
                element,
                "only exactly one, optional, list of, list of at most N (2 or more), and one or more can be written",
            );
        }
    })
}

fn type_name(t: &TypeRef) -> String {
    match t {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::String => "text",
            PrimType::Int => "integer",
            PrimType::Decimal => "decimal",
            PrimType::Bool => "boolean",
            PrimType::Id => "identifier",
        }
        .to_string(),
        TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => target.clone(),
    }
}

/// `measure in UNIT` for a measure, else the type's name.
fn measure_name(t: &TypeRef, unit: Option<&crate::types::Unit>) -> String {
    match unit {
        Some(u) => format!("measure in {}", u.name),
        None => type_name(t),
    }
}

/// ` with 2 decimals`, after the unit of a measure.
fn decimals_text(d: Option<i64>) -> String {
    d.map(|d| format!(" with {d} decimals")).unwrap_or_default()
}

fn attr_type(a: &Attribute) -> Result<String> {
    let m = mult(&a.id, &a.multiplicity)?;
    let reference = match a.kind {
        AttrKind::Value => "",
        AttrKind::Ref if a.multiplicity.upper != Some(1) => "references to ",
        AttrKind::Ref => "reference to ",
    };
    Ok(format!(
        "{m}{reference}{}{}{}{}",
        measure_name(&a.r#type, a.unit.as_ref()),
        decimals_text(a.decimals),
        length_text(a.length),
        range_text_with(&a.range, a.decimals.unwrap_or(0) as u32)
    ))
}

/// ` of at most 80 characters`, after `text`.
fn length_text(length: Option<i64>) -> String {
    length
        .map(|n| format!(" of at most {n} characters"))
        .unwrap_or_default()
}

fn statemachine_head(c: &Class, sm: &StateMachine) -> String {
    format!(
        "State machine {} for {} {}:",
        sm.name,
        article(&c.name, false),
        c.name
    )
}

/// A value of an enumeration with its other names, e.g. `Eco (also called
/// Economy)` (step 37a).
fn value_name(l: &crate::ir::EnumLiteral) -> String {
    if l.synonyms.is_empty() {
        l.name.clone()
    } else {
        format!("{} (also called {})", l.name, l.synonyms.join(" or "))
    }
}

/// A state with its markers, e.g. `Draft (initial)`, `Running (also called
/// Active)`, `Idle (initial, also called Waiting)`.
fn state_line(sm: &StateMachine, st: &State) -> String {
    let initial = st.id == sm.initial;
    let marker = match (initial, st.r#final) {
        (true, true) => "initial and final",
        (true, false) => "initial",
        (false, true) => "final",
        (false, false) => "",
    };
    let others = if st.synonyms.is_empty() {
        String::new()
    } else {
        format!("also called {}", st.synonyms.join(" or "))
    };
    match (marker.is_empty(), others.is_empty()) {
        (true, true) => st.name.clone(),
        (false, true) => format!("{} ({marker})", st.name),
        (true, false) => format!("{} ({others})", st.name),
        (false, false) => format!("{} ({marker}, {others})", st.name),
    }
}

/// The event with its parameters, e.g. `pay with amount (decimal)`.
/// A parameter's type: `list of at most 8 integer from 0 to 1000`.
fn param_type(p: &Parameter) -> String {
    format!(
        "{}{}{}{}{}",
        p.capacity
            .map_or(String::new(), |n| format!("list of at most {n} ")),
        measure_name(&p.r#type, p.unit.as_ref()),
        decimals_text(p.decimals),
        length_text(p.length),
        range_text_with(&p.range, p.decimals.unwrap_or(0) as u32)
    )
}

/// `Operation median with values (…) gives integer from 0 to 4095 or refuses.`:
/// the contract.
pub fn operation_line(o: &Operation) -> String {
    operation_head(o, ".")
}

/// An operation and its body, as one text: what a review compares.
pub fn operation_text(o: &Operation) -> Result<String> {
    if o.cases.is_empty() {
        return Ok(operation_line(o));
    }
    let mut s = operation_head(o, ":");
    for c in &o.cases {
        s.push_str(&format!("\n  - {}", case_text(o, c)?));
    }
    Ok(s)
}

/// `0 if the value is less than 0`, `refuses otherwise`.
/// `… if the e is a Binary [and …]` tests the kind of the decreasing
/// parameter (step 35e).
fn case_text(o: &Operation, c: &Case) -> Result<String> {
    let element = o.id.as_str();
    let result = match &c.result {
        Some(v) => value(element, v, 0)?,
        None => "refuses".to_string(),
    };
    let kind = match (&c.kind, &o.measure) {
        (Some(k), Some(m)) => Some(format!("the {} is {} {k}", words(m), article(k, false))),
        (Some(_), None) => return err(element, "a kind test without a decreasing parameter"),
        _ => None,
    };
    Ok(match (kind, &c.condition) {
        (Some(k), Some(g)) => format!("{result} if {k} and {}", condition(element, g)?),
        (Some(k), None) => format!("{result} if {k}"),
        (None, Some(g)) => format!("{result} if {}", condition(element, g)?),
        (None, None) => format!("{result} otherwise"),
    })
}

fn operation_head(o: &Operation, end: &str) -> String {
    let mut s = format!("Operation {}", words(&o.name));
    if let Some(c) = &o.context {
        s.push_str(&format!(" for {} {c}", article(c, false)));
    }
    if !o.params.is_empty() {
        let ps: Vec<String> = o
            .params
            .iter()
            .map(|p| format!("{} ({})", words(&p.name), param_type(p)))
            .collect();
        s.push_str(&format!(" with {}", ps.join(" and ")));
    }
    s.push_str(&format!(" gives {}", param_type(&o.result)));
    if o.refuses {
        s.push_str(" or refuses");
    }
    if let Some(n) = &o.measure {
        s.push_str(&format!(", decreasing the {}", words(n)));
    }
    s.push_str(end);
    s
}

fn event_text(t: &Transition) -> String {
    if let Some(ms) = t.after {
        return format!("after {}", super::names::duration_words(ms));
    }
    let mut s = words(&t.event.name);
    if !t.event.params.is_empty() {
        let ps: Vec<String> = t
            .event
            .params
            .iter()
            .map(|p| format!("{} ({})", words(&p.name), param_type(p)))
            .collect();
        s.push_str(&format!(" with {}", ps.join(" and ")));
    }
    s
}

/// The guard and effects of a transition: ` if …` and `, then …`.
fn guard_and_effects(t: &Transition) -> Result<String> {
    let mut s = String::new();
    if let Some(g) = &t.guard {
        s.push_str(&format!(" if {}", condition(&t.id, g)?));
    }
    let mut es: Vec<String> = t
        .effect
        .iter()
        .map(|a| {
            let v = value(&t.id, &a.value, 0)?;
            // A call as the whole value is in parentheses: without them it
            // reads as the call of a bridge (`set the X to the result of …`).
            let v = if matches!(a.value, crate::ir::Expr::Invoke { .. }) {
                format!("({v})")
            } else {
                v
            };
            Ok(format!("set the {} to {v}", words(last_segment(&a.target))))
        })
        .collect::<Result<_>>()?;
    for c in &t.calls {
        let mut call = format!(
            "set the {} to the result of {}",
            words(last_segment(&c.target)),
            words(&c.operation)
        );
        if !c.args.is_empty() {
            let args: Vec<String> = c
                .args
                .iter()
                .map(|a| value(&t.id, a, 0))
                .collect::<Result<_>>()?;
            call.push_str(&format!(" with ({})", args.join(", ")));
        }
        if c.refuse {
            call.push_str(" or refuse");
        }
        es.push(call);
    }
    for u in &t.updates {
        let list = words(last_segment(&u.target));
        es.push(match (&u.op, &u.value) {
            (ListOp::Append, Some(v)) => format!("add {} to the {list}", value(&t.id, v, 0)?),
            (ListOp::Clear, None) => format!("clear the {list}"),
            _ => return err(&t.id, "add takes a value, clear does not"),
        });
    }
    if !es.is_empty() {
        s.push_str(&format!(", then {}", es.join(" and ")));
    }
    if let Some(a) = &t.afterwards {
        s.push_str(&format!(", afterwards {}", condition(&t.id, a)?));
    }
    Ok(s)
}

/// A transition line without its dash, e.g. `on place, Draft becomes Placed`.
fn transition_line(t: &Transition) -> Result<String> {
    let on = if t.after.is_some() { "" } else { "on " };
    Ok(format!(
        "{on}{}, {} becomes {}{}",
        event_text(t),
        last_segment(&t.source),
        last_segment(&t.target),
        guard_and_effects(t)?
    ))
}

/// A transition as a diagram label: the event, guard and effects without the
/// states, e.g. `place if the item count is greater than 0`.
/// The `if` condition of a transition, in controlled natural language.
pub fn guard_condition(t: &Transition) -> Result<Option<String>> {
    t.guard.as_ref().map(|g| condition(&t.id, g)).transpose()
}

pub fn transition_label(t: &Transition) -> Result<String> {
    Ok(format!("{}{}", event_text(t), guard_and_effects(t)?))
}

/// The type of an attribute as the language spells it, e.g. `list of Order`.
pub fn attribute_type(a: &Attribute) -> Result<String> {
    attr_type(a)
}

/// The multiplicity of an association end as the language spells it.
pub fn end_line(e: &AssociationEnd) -> Result<String> {
    // `spaces, also called rooms` (step 37a).
    let others = if e.synonyms.is_empty() {
        String::new()
    } else {
        format!(
            ", also called {}",
            e.synonyms
                .iter()
                .map(|s| words(s))
                .collect::<Vec<_>>()
                .join(" or ")
        )
    };
    Ok(format!(
        "{}{others}: {}{}",
        words(&e.name),
        mult(&e.id, &e.multiplicity)?,
        e.participant
    ))
}

fn statemachine(c: &Class, sm: &StateMachine, detail: Detail) -> Result<String> {
    let mut s = statemachine_head(c, sm);
    s.push('\n');
    desc(&mut s, &sm.description, "", detail);
    let states: Vec<String> = sm.states.iter().map(|st| state_line(sm, st)).collect();
    if detail != Detail::Structure && sm.states.iter().any(|st| st.description.is_some()) {
        s.push_str("  - states:\n");
        for (line, st) in states.iter().zip(&sm.states) {
            s.push_str(&format!("    - {line}\n"));
            desc(&mut s, &st.description, "      ", detail);
        }
    } else {
        s.push_str(&format!("  - states: {}\n", states.join(", ")));
    }
    for t in &sm.transitions {
        s.push_str(&format!("  - {}\n", transition_line(t)?));
        desc(&mut s, &t.description, "    ", detail);
    }
    Ok(s)
}

/// A condition that runs to the end of its sentence: inside `and` or `or`,
/// it needs parentheses.
fn is_quantifier(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Exists { .. } | Expr::ForAll { .. } | Expr::ElementsOf { .. } | Expr::Parts { .. }
    )
}

fn is_connector(e: &Expr) -> Option<&'static str> {
    match e {
        Expr::Binary {
            op: BinaryOp::And, ..
        } => Some("and"),
        Expr::Binary {
            op: BinaryOp::Or, ..
        } => Some("or"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::article;

    #[test]
    fn articles() {
        for (word, want) in [
            ("Order", "An"),
            ("Customer", "A"),
            ("Unary", "A"),
            ("Unit", "A"),
            ("User", "A"),
            ("Update", "An"),
            ("Umbrella", "An"),
            ("Euro", "A"),
            ("Event", "An"),
            ("OneTime", "A"),
            ("Invoice", "An"),
            ("Attribute", "An"),
        ] {
            assert_eq!(article(word, true), want, "{word}");
        }
    }
}
