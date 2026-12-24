//! The elements of a model as sentences, for review pages and navigation.

use super::*;

/// What kind of model element an [`Element`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementKind {
    Model,
    Enum,
    Literal,
    Class,
    Attribute,
    /// A derived value: `The excess of a Pump is …`.
    Derived,
    Rule,
    StateMachine,
    State,
    Transition,
    Association,
    End,
    Operation,
    Query,
    Requirement,
    /// An element defined in code, known at the structure level.
    Code,
    /// An instance: `The House Courtyard has:`.
    Instance,
    /// A value or link written for an instance: `plot area: 300`.
    Slot,
}

impl ElementKind {
    /// The element kind in plain words, e.g. `state machine`.
    pub fn words(self) -> &'static str {
        match self {
            ElementKind::Model => "model",
            ElementKind::Enum => "enumeration",
            ElementKind::Literal => "value",
            ElementKind::Class => "class",
            ElementKind::Attribute => "attribute",
            ElementKind::Derived => "derived value",
            ElementKind::Rule => "rule",
            ElementKind::StateMachine => "state machine",
            ElementKind::State => "state",
            ElementKind::Transition => "transition",
            ElementKind::Association => "association",
            ElementKind::End => "association end",
            ElementKind::Operation => "operation",
            ElementKind::Query => "query",
            ElementKind::Requirement => "requirement",
            ElementKind::Code => "element defined in code",
            ElementKind::Instance => "instance",
            ElementKind::Slot => "value",
        }
    }
}

/// One model element as the language spells it, without its children: the
/// unit of review diffs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// The IR identifier, e.g. `Order.total`.
    pub id: String,
    /// The top-level declaration it belongs to (a class, enumeration or
    /// association name); empty for the model itself.
    pub owner: String,
    pub kind: ElementKind,
    /// The canonical line, e.g. `total: decimal` (one line).
    pub text: String,
    pub description: Option<String>,
}

/// Every element of a model, in canonical order.
pub fn hand_elements(model: &Model) -> Result<Vec<Element>> {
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
    push(
        &model.name,
        "",
        ElementKind::Model,
        header(model),
        &model.description,
    );
    for d in &model.declared {
        push(&d.id, "", ElementKind::Code, code_line(d), &d.description);
    }
    for e in &model.enums {
        push(
            &e.id,
            &e.name,
            ElementKind::Enum,
            format!("{} {} is one of:", article(&e.name, true), e.name),
            &e.description,
        );
        for l in &e.literals {
            push(
                &l.id,
                &e.name,
                ElementKind::Literal,
                l.name.clone(),
                &l.description,
            );
        }
    }
    for o in &model.operations {
        push(
            &o.id,
            &o.id,
            ElementKind::Operation,
            operation_text(o)?,
            &o.description,
        );
    }
    for c in &model.classes {
        push(
            &c.id,
            &c.name,
            ElementKind::Class,
            class_head(c)?,
            &c.description,
        );
        for a in &c.attrs {
            push(
                &a.id,
                &c.name,
                ElementKind::Attribute,
                attribute_line(a)?,
                &a.description,
            );
        }
        for d in &c.derived {
            push(
                &d.id,
                &c.name,
                ElementKind::Derived,
                derived_line(c, d)?,
                &d.description,
            );
        }
        for inv in &c.invariants {
            let text = format!("{} {}.", rule_head(c, inv), rule_condition(inv)?);
            push(&inv.id, &c.name, ElementKind::Rule, text, &inv.description);
        }
        if let Some(sm) = &c.statemachine {
            push(
                &sm.id,
                &c.name,
                ElementKind::StateMachine,
                statemachine_head(c, sm),
                &sm.description,
            );
            for st in &sm.states {
                push(
                    &st.id,
                    &c.name,
                    ElementKind::State,
                    state_line(sm, st),
                    &st.description,
                );
            }
            for t in &sm.transitions {
                push(
                    &t.id,
                    &c.name,
                    ElementKind::Transition,
                    transition_line(t)?,
                    &t.description,
                );
            }
        }
    }
    for a in &model.associations {
        push(
            &a.id,
            &a.name,
            ElementKind::Association,
            format!("Association {}:", a.name),
            &a.description,
        );
        for e in &a.ends {
            push(
                &e.id,
                &a.name,
                ElementKind::End,
                hand_end_line(e)?,
                &e.description,
            );
        }
    }
    for q in &model.queries {
        push(
            &q.id,
            &q.id,
            ElementKind::Query,
            hand_query_text(q)?,
            &q.description,
        );
    }
    for r in &model.requirements {
        push(
            &r.id,
            &r.id,
            ElementKind::Requirement,
            requirement_text(model, r)?,
            &r.description,
        );
    }
    // Instances, then each value written, so that a review reads a changed
    // value as one sentence.
    for i in &model.instances {
        push(
            &i.name,
            &i.name,
            ElementKind::Instance,
            format!("The {} {}.", last_segment(&i.class), i.name),
            &i.description,
        );
        for slot in &i.slots {
            push(
                &format!("{}.{}", i.name, last_segment(&slot.feature)),
                &i.name,
                ElementKind::Slot,
                super::instances::slot_text(i, slot)?,
                &None,
            );
        }
    }
    Ok(out)
}

/// A requirement as written, without its description: its head, then the
/// elements that meet it, one per line.
pub fn requirement_text(model: &Model, r: &Requirement) -> Result<String> {
    let mut s = requirement_head(r);
    for id in &r.satisfied_by {
        s.push_str(&format!("\n  - {}", hand_trace_item(model, r, id)?));
    }
    Ok(s)
}
