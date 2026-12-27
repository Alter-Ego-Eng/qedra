//! `What happens when …?` (step 55c): one step of the interpreter of state
//! machines (`qed_sim`), whose calls are checked against its contract and
//! kept back to back with the gate's semantics; no second evaluator.

use qed_cartridge_api::bounded::{self, Kind};
use qed_cartridge_api::targets::Outcome;
use qed_model::answers::{Answer, Finding};
use qed_model::ir::Model;
use qed_model::questions::{Question, Setting};
use qed_model::tuml::names::words;
use qed_model::tuml::question::Read;
use qed_sim::{Object, Sim, Step, Val};

use crate::Stop;
use crate::answering::{nothing, position, quote};
use crate::subject::{Hidden, Subject, error, listed, unknown};

pub(crate) fn happens(subject: &Subject, read: &Read) -> Result<Answer, Stop> {
    let Question::Happening {
        subject: class,
        state,
        values,
        event,
        arguments,
    } = &read.question
    else {
        return Err(Stop::Failed("not a question of what happens".into()));
    };
    let at = |t: &str| position(read, t);
    let c = match class {
        Some(name) => subject.class(name).ok_or_else(|| {
            let names: Vec<String> = subject.all.classes.iter().map(|c| c.name.clone()).collect();
            let message = format!("the model has no class {name}; it has {}", listed(&names));
            Stop::from(unknown(at(name), name, message, names))
        })?,
        None => return Err(error(at(state), "say of which class: `a Pump in Running`").into()),
    };
    let lowered = qed_model::lowering::lower(&subject.all);
    let sims = Sim::classes(&lowered).map_err(|e| {
        Stop::from(error(
            at(event),
            format!("the interpreter does not run this model: {e}"),
        ))
    })?;
    let Some(sim) = sims.iter().find(|s| s.class().class.id == c.id) else {
        return Err(error(at(&c.name), format!("a {} has no state machine", c.name)).into());
    };
    let machine = sim.class().machine.expect("a class with a machine");
    let states: Vec<String> = machine.states.iter().map(|s| s.name.clone()).collect();
    let Some(k) = machine
        .states
        .iter()
        .position(|s| s.name == *state || s.synonyms.contains(state))
    else {
        // A state that holds others: an object is in one of those.
        let written = c.statemachine.iter().flat_map(|m| &m.states);
        let holds = written
            .filter(|s| s.name == *state || s.synonyms.contains(state))
            .any(|s| s.inner_initial.is_some());
        let message = if holds {
            format!(
                "{state} holds other states: say which the {} is in; it has {}",
                c.name,
                listed(&states)
            )
        } else {
            format!(
                "a {} has no state {state}; it has {}",
                c.name,
                listed(&states)
            )
        };
        return Err(unknown(at(state), state, message, states).into());
    };
    let object = object(&lowered, sim, k, values, read)?;
    let events: Vec<String> = sim.class().events.iter().map(|e| words(&e.name)).collect();
    let Some(e) = events.iter().position(|e| e == event) else {
        let message = format!(
            "a {} has no event {event}; it has {}",
            c.name,
            listed(&events)
        );
        return Err(unknown(at(event), event, message, events).into());
    };
    let ev = &sim.class().events[e];
    let mut args = Vec::new();
    for (p, kind) in ev.params.iter().zip(&ev.kinds) {
        let name = words(&p.name);
        let Some(s) = arguments.iter().find(|s| s.name == name) else {
            return Err(error(
                at(event),
                format!("{event} takes the {name}: give it a value"),
            )
            .into());
        };
        args.push(match value(&lowered, kind, p.decimals, s, read)? {
            Val::Int(n) => n,
            Val::Bool(b) => i64::from(b),
            Val::Enum(i) => i as i64,
            Val::List(_) => 0,
        });
    }
    let params: Vec<String> = ev.params.iter().map(|p| words(&p.name)).collect();
    if let Some(s) = arguments.iter().find(|s| !params.contains(&s.name)) {
        let message = format!("{event} takes no {}; it takes {}", s.name, listed(&params));
        return Err(unknown(at(&s.name), &s.name, message, params).into());
    }
    let from: Vec<_> = ev
        .transitions
        .iter()
        .filter(|t| t.source == machine.states[k].id)
        .collect();
    for call in from.iter().flat_map(|t| &t.calls) {
        if let Some(o) = lowered
            .operations
            .iter()
            .find(|o| o.id == call.operation && o.cases.is_empty())
        {
            return Err(error(
                at(event),
                format!(
                    "what happens depends on the operation {}, which the model leaves to a library",
                    words(&o.name)
                ),
            )
            .into());
        }
    }
    let (outcome, after, taken) = sim.fire(
        &object,
        &Step {
            event: e,
            args,
            results: Vec::new(),
        },
    );
    let mut hidden = Hidden::default();
    let mut findings = Vec::new();
    let target = &machine.states[after.state];
    if outcome == Outcome::Ok {
        findings.push(Finding::Outcome {
            source: machine.states[k].name.clone(),
            target: target.name.clone(),
            quotes: taken
                .and_then(|t| quote(subject, qed_model::nested::written(&t).0, &mut hidden))
                .into_iter()
                .collect(),
        });
        for ((v, old), new) in sim
            .class()
            .values
            .iter()
            .zip(&object.values)
            .zip(&after.values)
        {
            if old == new {
                continue;
            }
            if subject.sensitive(&v.attr.id).is_some() {
                hidden.add(&v.attr.id);
                continue;
            }
            findings.push(Finding::Change {
                attribute: words(&v.attr.name),
                value: written(&lowered, &v.kind, v.attr.decimals, new),
            });
        }
    } else {
        findings.push(Finding::Refused {
            reason: match outcome {
                Outcome::OutOfRange => "out of range",
                Outcome::NotAllowed => "no transition takes it",
                Outcome::RuleBroken => "rule would break",
                Outcome::InvalidArgument => "invalid argument",
                _ => "no condition holds",
            }
            .into(),
            quotes: from
                .iter()
                .filter_map(|t| quote(subject, &t.id, &mut hidden))
                .collect(),
        });
    }
    Ok(Answer {
        findings,
        hidden: hidden.names(),
        ..nothing()
    })
}

/// The object asked about: in its state, with the values given, and the
/// initial values of the others.
fn object(
    model: &Model,
    sim: &Sim,
    state: usize,
    given: &[Setting],
    read: &Read,
) -> Result<Object, Stop> {
    let (_, mut object) = sim.init();
    object.state = state;
    let class = sim.class();
    let names: Vec<String> = class.values.iter().map(|v| words(&v.attr.name)).collect();
    for s in given {
        let at = position(read, &s.name);
        let Some(i) = names.iter().position(|n| *n == s.name) else {
            let message = format!(
                "a {} has no {}; it has the {}",
                class.class.name,
                s.name,
                listed(&names)
            );
            return Err(unknown(at, &s.name, message, names.clone()).into());
        };
        let v = &class.values[i];
        if v.capacity.is_some() {
            return Err(error(at, format!("the {} is a list: it starts empty", s.name)).into());
        }
        let x = value(model, &v.kind, v.attr.decimals, s, read)?;
        if let (Val::Int(n), Some(r)) = (&x, bounded::range(&v.kind))
            && !(r.min..=r.max).contains(n)
        {
            return Err(error(at, format!("the {} cannot be {}", s.name, s.value)).into());
        }
        object.values[i] = x;
    }
    for (v, name) in class.values.iter().zip(&names) {
        if v.initial.is_none() && v.capacity.is_none() && !given.iter().any(|s| s.name == *name) {
            return Err(error(
                position(read, &class.class.name),
                format!("the {name} has no initial value: say `with the {name} …`"),
            )
            .into());
        }
    }
    if let Some(r) = class
        .class
        .invariants
        .iter()
        .find(|r| sim.holds_expr(&object, &r.expr) == Some(false))
    {
        return Err(error(
            position(read, &class.class.name),
            format!(
                "no {} is so: the rule \"{}\" would not hold",
                class.class.name,
                words(&r.name)
            ),
        )
        .into());
    }
    Ok(object)
}

/// A value of a question, as the interpreter holds it: a number of a
/// measure with decimals as a count of its resolution.
fn value(
    model: &Model,
    kind: &Kind,
    decimals: Option<i64>,
    s: &Setting,
    read: &Read,
) -> Result<Val, Stop> {
    let wrong = |what: &str| -> Stop {
        error(
            position(read, &s.value),
            format!("the {} is {what}, not {}", s.name, s.value),
        )
        .into()
    };
    match kind {
        Kind::BoolKind => match s.value.as_str() {
            "true" => Ok(Val::Bool(true)),
            "false" => Ok(Val::Bool(false)),
            _ => Err(wrong("true or false")),
        },
        Kind::EnumKind { enumeration } => {
            let e = model.enums.iter().find(|e| e.id == *enumeration);
            e.and_then(|e| {
                e.literals
                    .iter()
                    .position(|l| l.name == s.value || l.synonyms.contains(&s.value))
            })
            .map(Val::Enum)
            .ok_or_else(|| {
                let names: Vec<String> = e
                    .iter()
                    .flat_map(|e| &e.literals)
                    .map(|l| l.name.clone())
                    .collect();
                let message = format!("the {} is one of {}", s.name, listed(&names));
                unknown(position(read, &s.value), &s.value, message, names).into()
            })
        }
        Kind::IntKind { .. } => {
            let (sign, digits) = match s.value.strip_prefix("negative ") {
                Some(d) => (-1, d),
                None => (1, s.value.as_str()),
            };
            let places = decimals.unwrap_or(0).clamp(0, 9) as usize;
            let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
            if part.len() > places {
                return Err(wrong(&format!("a number of at most {places} decimals")));
            }
            format!("{whole}{part}{}", "0".repeat(places - part.len()))
                .parse::<i64>()
                .map(|n| Val::Int(sign * n))
                .map_err(|_| wrong("a number"))
        }
    }
}

/// A value as a question writes it.
fn written(model: &Model, kind: &Kind, decimals: Option<i64>, v: &Val) -> String {
    match v {
        Val::Bool(b) => b.to_string(),
        Val::Int(n) => {
            let places = decimals.unwrap_or(0).clamp(0, 9) as usize;
            let digits = format!("{:0>1$}", n.unsigned_abs(), places + 1);
            let (whole, part) = digits.split_at(digits.len() - places);
            format!(
                "{}{whole}{}{part}",
                if *n < 0 { "negative " } else { "" },
                if places > 0 { "." } else { "" }
            )
        }
        Val::Enum(i) => match kind {
            Kind::EnumKind { enumeration } => model
                .enums
                .iter()
                .find(|e| e.id == *enumeration)
                .and_then(|e| e.literals.get(*i))
                .map_or_else(|| i.to_string(), |l| l.name.clone()),
            _ => i.to_string(),
        },
        Val::List(items) => {
            let all: Vec<String> = items
                .iter()
                .map(|x| written(model, kind, decimals, x))
                .collect();
            format!("\"{}\"", all.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_with_their_decimals() {
        let m = qed_model::metamodels::qed();
        let k = Kind::BoolKind;
        for (n, d, text) in [
            (7199, Some(2), "71.99"),
            (5, Some(2), "0.05"),
            (-5, None, "negative 5"),
            (0, None, "0"),
        ] {
            assert_eq!(written(m, &k, d, &Val::Int(n)), text);
        }
    }
}
