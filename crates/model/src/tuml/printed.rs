//! A model printed from models (step 56a): the transformation
//! `model/transformations/tuml.tuml` and the printing grammar
//! `model/grammar/tuml.print.ebnf`, both compiled to Rust by the self
//! cartridge (`generated/self/rust/sentences_of.rs`, `printer.rs`).

use serde_json::Value;

use super::names::last_segment;
use super::print::{Detail, Element, ElementKind, PrintError, article, summary};
use crate::ir::{AssociationEnd, Attribute, Expr, Instance, Model, Query, Requirement, Transition};
use crate::sentences_of as made;

/// `model` as the language writes it, with descriptions to `detail`.
pub fn print_with(model: &Model, detail: Detail) -> Result<String, PrintError> {
    let document = match detail {
        Detail::Full => crate::sentences_of::run(model),
        _ => crate::sentences_of::run(&cut(model, detail)?),
    }
    .map_err(refused)?;
    crate::printer::print(&document).ok_or_else(|| PrintError {
        element: model.name.clone(),
        message: "the printing grammar has no sentence for a part of this model".into(),
    })
}

/// A condition as the language writes it: `the remaining is at most 100`.
pub fn condition_text(e: &Expr) -> Result<String, PrintError> {
    condition("", e)
}

/// A value as the language writes it: `the delivered plus the remaining`.
pub fn value_text(e: &Expr) -> Result<String, PrintError> {
    crate::printer::value(e).ok_or_else(|| PrintError {
        element: String::new(),
        message: "the printing grammar has no sentence for this value".into(),
    })
}

/// The type of an attribute as the language spells it, e.g. `list of Order`.
pub fn attribute_type(a: &Attribute) -> Result<String, PrintError> {
    part(
        &a.id,
        made::attribute_line(a),
        crate::printer::attribute_type,
    )
}

/// An association end as the language writes it: `pets: list of Pet`.
pub fn end_line(e: &AssociationEnd) -> Result<String, PrintError> {
    part(&e.id, made::end_line(e), crate::printer::end_text)
}

/// A transition as a diagram label: the event, guard and effects without
/// the states, e.g. `place if the item count is greater than 0`.
pub fn transition_label(t: &Transition) -> Result<String, PrintError> {
    part(
        &t.id,
        made::transition_line(t),
        crate::printer::transition_label,
    )
}

/// What an action of a state does, as it is written after `entering
/// Running, `: the effects of a transition are printed the same way.
pub fn action_text(id: &str, a: &crate::ir::StateAction) -> Result<String, PrintError> {
    let label = transition_label(&Transition {
        id: id.to_string(),
        source: String::new(),
        target: String::new(),
        event: crate::ir::Event {
            name: "it".into(),
            params: Vec::new(),
        },
        guard: None,
        effect: a.effect.clone(),
        updates: a.updates.clone(),
        calls: Vec::new(),
        afterwards: None,
        after: None,
        description: None,
        stays: false,
        completion: false,
    })?;
    Ok(label.trim_start_matches("it, then ").to_string())
}

/// A query as written: its head, then its result on the next line.
pub fn query_text(q: &Query) -> Result<String, PrintError> {
    part(
        &q.id,
        made::query_declaration(q),
        crate::printer::query_text,
    )
}

/// The most characters of the texts that say nothing themselves, as the
/// language says it, when the model does.
pub fn text_maximum(model: &Model) -> Result<Option<String>, PrintError> {
    if model.text_maximum.is_none() {
        return Ok(None);
    }
    let text = part(
        &model.name,
        made::text_maximum(model),
        crate::printer::block,
    )?;
    Ok(Some(text.trim_end().to_string()))
}

/// A kind of text as the language declares it (`A RunId is text written as
/// …`), without its description.
pub fn format_text(f: &crate::ir::TextFormat) -> Result<String, PrintError> {
    let mut alone = f.clone();
    alone.description = None;
    let text = part(
        &f.id,
        made::format_declaration(&alone),
        crate::printer::block,
    )?;
    Ok(text.trim_end().to_string())
}

/// One instance as the language writes it (`The Room Galley has: …`), for a
/// patch that replaces it.
pub fn instance_text(i: &Instance) -> Result<String, PrintError> {
    part(
        &i.name,
        made::instance_declaration(i),
        crate::printer::instance,
    )
}

/// A part of a model: its sentence made alone, then printed by one rule.
fn part<T>(
    element: &str,
    sentence: Result<T, String>,
    print: fn(&T) -> Option<String>,
) -> Result<String, PrintError> {
    let sentence = sentence.map_err(|message| PrintError {
        element: element.to_string(),
        message,
    })?;
    print(&sentence).ok_or_else(|| PrintError {
        element: element.to_string(),
        message: "the printing grammar has no sentence for it".into(),
    })
}

/// The condition of `element`.
pub(crate) fn condition(element: &str, e: &Expr) -> Result<String, PrintError> {
    crate::printer::condition(e).ok_or_else(|| PrintError {
        element: element.to_string(),
        message: "a condition must be a comparison".into(),
    })
}

/// The refusals of the transformation (`element: message` lines) as one error.
fn refused(text: String) -> PrintError {
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    let (element, message) = first.split_once(": ").unwrap_or(("", first));
    let mut message = message.to_string();
    if !rest.is_empty() {
        message = format!("{message}\n{rest}");
    }
    PrintError {
        element: element.to_string(),
        message,
    }
}

/// `model` cut down to a level of detail: descriptions summarised or
/// removed, and the cases of operations left out.
pub fn cut(model: &Model, detail: Detail) -> Result<Model, PrintError> {
    let fail = |e: serde_json::Error| PrintError {
        element: model.name.clone(),
        message: e.to_string(),
    };
    let mut input = serde_json::to_value(model).map_err(fail)?;
    descriptions(&mut input, detail);
    if let Some(Value::Array(operations)) = input.get_mut("operations") {
        for o in operations {
            o["cases"] = Value::Array(Vec::new());
        }
    }
    serde_json::from_value(input).map_err(fail)
}

/// Every description in `v` summarised, or removed for the structure.
fn descriptions(v: &mut Value, detail: Detail) {
    match v {
        Value::Object(fields) => {
            for (k, x) in fields.iter_mut() {
                match x {
                    Value::String(text) if k == "description" => {
                        *x = match detail {
                            Detail::Summary => Value::String(summary(text)),
                            _ => Value::Null,
                        };
                    }
                    _ => descriptions(x, detail),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|x| descriptions(x, detail)),
        _ => {}
    }
}

/// Every element of a model, in canonical order, each as the language
/// writes it without its description: the unit of review diffs. Each is
/// made by its mapping within the model, then printed by its rule.
pub fn elements(model: &Model) -> Result<Vec<Element>, PrintError> {
    let bare = without_descriptions(model)?;
    let w = made::within_input(&bare);
    let mut out = Vec::new();
    let mut push = |id: &str, owner: &str, kind, text: String, d: &Option<String>| {
        out.push(Element {
            id: id.to_string(),
            owner: owner.to_string(),
            kind,
            text,
            description: d.clone(),
        });
    };
    let first = |t: String| t.lines().next().unwrap_or("").to_string();
    let whole = |t: String| t.trim_end().to_string();
    // A head and its result on the next line, read as one sentence.
    let joined = |t: String| t.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    let p = crate::printer::block;
    push(
        &model.name,
        "",
        ElementKind::Model,
        first(part(&model.name, w.head(&bare), crate::printer::head)?),
        &model.description,
    );
    for (d, b) in model.declared.iter().zip(&bare.declared) {
        let t = part(&d.id, w.code_declaration(b), p)?;
        push(&d.id, "", ElementKind::Code, first(t), &d.description);
    }
    for e in &model.enums {
        let head = format!("{} {} is one of:", article(&e.name, true), e.name);
        push(&e.id, &e.name, ElementKind::Enum, head, &e.description);
        for l in &e.literals {
            let (id, name) = (&l.id, l.name.clone());
            push(id, &e.name, ElementKind::Literal, name, &l.description);
        }
    }
    if model.text_maximum.is_some() {
        let t = whole(part(&model.name, w.text_maximum(&bare), p)?);
        push("text maximum", "", ElementKind::TextFormat, t, &None);
    }
    // A kind shipped with qed is no part of the model's own text.
    for (f, b) in model.formats.iter().zip(&bare.formats) {
        if !f.shipped {
            let t = whole(part(&f.id, w.format_declaration(b), p)?);
            push(&f.id, &f.name, ElementKind::TextFormat, t, &f.description);
        }
    }
    for (o, b) in model.operations.iter().zip(&bare.operations) {
        let t = whole(part(&o.id, w.operation_declaration(b), p)?);
        push(&o.id, &o.id, ElementKind::Operation, t, &o.description);
    }
    for (c, bc) in model.classes.iter().zip(&bare.classes) {
        let t = first(part(&c.id, w.class_declaration(bc), p)?);
        push(&c.id, &c.name, ElementKind::Class, t, &c.description);
        for (a, b) in c.attrs.iter().zip(&bc.attrs) {
            let t = part(&a.id, w.attribute_line(b), crate::printer::attribute_line)?;
            push(
                &a.id,
                &c.name,
                ElementKind::Attribute,
                whole(t),
                &a.description,
            );
        }
        for (d, b) in c.derived.iter().zip(&bc.derived) {
            let t = whole(part(&d.id, w.derived_declaration(b, bc), p)?);
            push(&d.id, &c.name, ElementKind::Derived, t, &d.description);
        }
        for (i, b) in c.invariants.iter().zip(&bc.invariants) {
            let t = joined(part(&i.id, w.rule_declaration(b, bc), p)?);
            push(&i.id, &c.name, ElementKind::Rule, t, &i.description);
        }
        let of = |p: &&crate::ir::Preference| p.class == c.id;
        let own = model.preferences.iter().filter(of);
        for (x, b) in own.zip(bare.preferences.iter().filter(of)) {
            let t = whole(part(&x.id, w.preference_declaration(b), p)?);
            push(&x.id, &c.name, ElementKind::Preference, t, &x.description);
        }
        if let (Some(sm), Some(bm)) = (&c.statemachine, &bc.statemachine) {
            let t = first(part(&sm.id, w.state_machine_declaration(bm, bc), p)?);
            push(
                &sm.id,
                &c.name,
                ElementKind::StateMachine,
                t,
                &sm.description,
            );
            for (st, b) in sm.states.iter().zip(&bm.states) {
                let mut t = part(&st.id, w.state_line(b, bm), crate::printer::state_name)?;
                if let Some(p) = &st.parent {
                    t += &format!(", inside {}", last_segment(p));
                }
                push(&st.id, &c.name, ElementKind::State, t, &st.description);
            }
            for st in &sm.states {
                for (leaving, action) in [(false, &st.entry), (true, &st.exit)] {
                    let Some(a) = action else { continue };
                    let words = super::syntax::action_words(leaving, &st.name);
                    let id = format!("{}[{words}]", sm.id);
                    let does = action_text(&id, a)?;
                    let text = format!("{words}, {does}");
                    push(&id, &c.name, ElementKind::Action, text, &a.description);
                }
            }
            for (t, b) in sm.transitions.iter().zip(&bm.transitions) {
                let text = part(&t.id, w.transition_line(b), crate::printer::transition_line)?;
                push(
                    &t.id,
                    &c.name,
                    ElementKind::Transition,
                    whole(text),
                    &t.description,
                );
            }
        }
    }
    for (a, ba) in model.associations.iter().zip(&bare.associations) {
        // Its readings are no elements: they are said with it.
        let mut head = format!("Association {}:", a.name);
        if !a.readings.is_empty() {
            let written = part(&a.id, w.association_declaration(ba), p)?;
            for line in written.trim_end().lines().skip(1 + a.ends.len()) {
                head += &format!("\n{line}");
            }
        }
        push(
            &a.id,
            &a.name,
            ElementKind::Association,
            head,
            &a.description,
        );
        for (e, b) in a.ends.iter().zip(&ba.ends) {
            let t = part(&e.id, w.end_line(b), crate::printer::end_text)?;
            push(&e.id, &a.name, ElementKind::End, t, &e.description);
        }
    }
    for (q, b) in model.queries.iter().zip(&bare.queries) {
        let t = part(&q.id, w.query_declaration(b), crate::printer::query_text)?;
        push(&q.id, &q.id, ElementKind::Query, t, &q.description);
    }
    for (r, b) in model.requirements.iter().zip(&bare.requirements) {
        let t = whole(part(&r.id, w.requirement_declaration(b, &bare), p)?);
        push(&r.id, &r.id, ElementKind::Requirement, t, &r.description);
    }
    for (s, b) in model.scenarios.iter().zip(&bare.scenarios) {
        let t = whole(part(&s.id, w.scenario_declaration(b), p)?);
        push(&s.id, &s.id, ElementKind::Scenario, t, &s.description);
    }
    for (x, b) in model.examples.iter().zip(&bare.examples) {
        let t = whole(part(&x.id, w.examples_declaration(b), p)?);
        push(&x.id, &x.id, ElementKind::Examples, t, &x.description);
    }
    // A preference for a class of a model this one uses.
    for (x, b) in model.preferences.iter().zip(&bare.preferences) {
        if !model.classes.iter().any(|c| c.id == x.class) {
            let t = whole(part(&x.id, w.preference_declaration(b), p)?);
            let owner = last_segment(&x.class);
            push(&x.id, owner, ElementKind::Preference, t, &x.description);
        }
    }
    for (a, b) in model.actors.iter().zip(&bare.actors) {
        let t = whole(part(&a.id, w.actor_declaration(b), p)?);
        push(&a.id, &a.name, ElementKind::Actor, t, &a.description);
    }
    for (r, b) in model.rights.iter().zip(&bare.rights) {
        let t = whole(part(&r.id, w.right_declaration(b), p)?);
        let actor = last_segment(&r.actor);
        push(&r.id, actor, ElementKind::Right, t, &r.description);
    }
    // Instances, then each value written, so that a review reads a changed
    // value as one sentence.
    for (i, bi) in model.instances.iter().zip(&bare.instances) {
        let head = format!("The {} {}.", last_segment(&i.class), i.name);
        push(
            &i.name,
            &i.name,
            ElementKind::Instance,
            head,
            &i.description,
        );
        for (slot, b) in i.slots.iter().zip(&bi.slots) {
            let id = format!("{}.{}", i.name, last_segment(&slot.feature));
            let t = whole(part(&id, w.slot_line(b), crate::printer::slot_line)?);
            push(&id, &i.name, ElementKind::Slot, t, &None);
        }
    }
    Ok(out)
}

/// `model` with every description removed, everything else kept.
fn without_descriptions(model: &Model) -> Result<Model, PrintError> {
    let fail = |e: serde_json::Error| PrintError {
        element: model.name.clone(),
        message: e.to_string(),
    };
    let mut input = serde_json::to_value(model).map_err(fail)?;
    descriptions(&mut input, Detail::Structure);
    serde_json::from_value(input).map_err(fail)
}

/// An element that meets a requirement, as the requirement names it
/// (`operation place order`, `Rule "positive total"`): the item the
/// requirement's mapping makes of it within `model`.
pub fn trace_item(model: &Model, r: &Requirement, id: &str) -> Result<String, PrintError> {
    let mut one = r.clone();
    one.satisfied_by = vec![id.to_string()];
    one.refines.clear();
    one.description = None;
    let w = made::within_input(model);
    let fail = |message: String| PrintError {
        element: r.id.clone(),
        message,
    };
    match w.requirement_declaration(&one, model).map_err(fail)? {
        crate::sentences::Block::RequirementDeclaration { mut items, .. } if items.len() == 1 => {
            Ok(items.remove(0))
        }
        _ => Err(fail(format!(
            "\"{id}\" is not an element this requirement can name"
        ))),
    }
}

/// The first line of a model as the language writes it: `Model Shop,
/// version 2, uses Common.`
pub fn header(model: &Model) -> Result<String, PrintError> {
    let mut bare = model.clone();
    bare.description = None;
    let line = part(&model.name, made::head(&bare), crate::printer::head)?;
    Ok(line.trim_end().to_string())
}

/// An element defined in code as the language declares it: `A Basket is
/// defined in code.`
pub fn code_line(d: &crate::ir::CodeElement) -> Result<String, PrintError> {
    let mut bare = d.clone();
    bare.description = None;
    let text = part(&d.id, made::code_declaration(&bare), crate::printer::block)?;
    Ok(text.trim_end().to_string())
}

/// A rule's condition as the language spells it.
pub fn rule_condition(inv: &crate::ir::Invariant) -> Result<String, PrintError> {
    condition(&inv.id, &inv.expr)
}

/// The `if` condition of a transition, in controlled natural language.
pub fn guard_condition(t: &Transition) -> Result<Option<String>, PrintError> {
    t.guard.as_ref().map(|g| condition(&t.id, g)).transpose()
}

/// A part of `are distinct` or `is one of`, as the language writes it
/// (`the ids of the literals of the enums`): a word class of the printing
/// grammar of the language.
pub(crate) fn collected(p: &crate::ir::Collected) -> String {
    let mut names: Vec<String> = Vec::new();
    if let Some(k) = &p.key {
        let w = super::names::words(super::names::last_segment(k));
        let (head, last) = match w.rsplit_once(' ') {
            Some((h, l)) => (format!("{h} "), l.to_string()),
            None => (String::new(), w.clone()),
        };
        names.push(format!("{head}{}", crate::naming::plural(&last)));
    }
    names.extend(
        p.path
            .iter()
            .rev()
            .map(|a| super::names::words(super::names::last_segment(a))),
    );
    format!("the {}", names.join(" of the "))
}
