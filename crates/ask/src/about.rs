//! Questions about what names, sets, refuses and allows: the model as an
//! instance of its metamodel.

use std::collections::BTreeSet;

use qed_model::answers::{Answer, Finding, Quote};
use qed_model::ir::{Class, Model, StateMachine, Transition};
use qed_model::questions::Question;
use qed_model::tuml::names::{camel, last_segment, words};
use qed_model::tuml::question::Read;

use crate::Stop;
use crate::answering::{found, nothing, position, quote, sentence};
use crate::references::{Reference, readers, references};
use crate::subject::{Hidden, Subject, class_in, error, listed, name_words, unknown};

/// The actions every class has; any other is an event of its machine.
const ACTIONS: [&str; 4] = ["create", "read", "change", "delete"];

pub(crate) fn about(
    subject: &Subject,
    read: &Read,
    q: &mut Question,
    limit: usize,
) -> Result<Answer, Stop> {
    let mut hidden = Hidden::default();
    // Of who may do what, a model that names no actors says nothing.
    if matches!(q, Question::Permissions { .. } | Question::Rights { .. })
        && subject.all.actors.is_empty()
    {
        return Ok(Answer {
            findings: vec![Finding::Silence {
                missing: "actors".into(),
            }],
            ..nothing()
        });
    }
    let findings = match q {
        Question::Readers { name, owner } => {
            let id = attribute(subject, read, name, owner)?;
            read_by_rules(subject, &id, &mut hidden)
        }
        Question::Setters { name, owner } => {
            let id = attribute(subject, read, name, owner)?;
            setters(subject, &id, &mut hidden)
        }
        Question::Uses { sort, name, owner } => {
            uses(subject, read, sort, name, owner, &mut hidden)?
        }
        Question::Refusals { name, owner } => {
            let (_, machine) = event(subject, read, name, owner)?;
            refusals(subject, machine, &camel(&split(name)), &mut hidden)
        }
        Question::Permissions {
            action,
            owner,
            query,
        } => permissions(subject, read, action, owner, query, &mut hidden)?,
        Question::Rights { actor } => {
            let (findings, rights) = rights(subject, read, actor, &mut hidden)?;
            return Ok(Answer {
                // Counted by right, not by the actor each comes from.
                found: Some(rights as i64),
                hidden: hidden.names(),
                ..found(findings, limit)
            });
        }
        _ => return Err(Stop::Failed("this question has no answer yet".into())),
    };
    Ok(Answer {
        hidden: hidden.names(),
        ..found(findings, limit)
    })
}

fn split(name: &str) -> Vec<String> {
    name.split(' ').map(str::to_string).collect()
}

/// The class `owner` names, as declared.
fn class<'s>(subject: &'s Subject, read: &Read, owner: &mut String) -> Result<&'s Class, Stop> {
    match subject.class(owner) {
        Some(c) => {
            *owner = c.name.clone();
            Ok(c)
        }
        None => {
            let names: Vec<String> = subject.all.classes.iter().map(|c| c.name.clone()).collect();
            let message = format!("the model has no class {owner}; it has {}", listed(&names));
            Err(unknown(position(read, owner), owner, message, names).into())
        }
    }
}

/// The attributes, derived values and ends of a class, its superclasses'
/// too: the name each is read by, its other names, and its id.
fn features(subject: &Subject, id: &str) -> Vec<(String, Vec<String>, String)> {
    let line = subject.lineage(id);
    let mut out = Vec::new();
    for c in &line {
        for a in &c.attrs {
            out.push((
                words(&a.name),
                a.synonyms.iter().map(|s| words(s)).collect(),
                a.id.clone(),
            ));
        }
        for d in &c.derived {
            out.push((words(&d.name), Vec::new(), d.id.clone()));
        }
    }
    for a in &subject.all.associations {
        for (k, e) in a.ends.iter().enumerate() {
            let other = a.ends.iter().enumerate().find(|(j, _)| *j != k);
            if other.is_some_and(|(_, o)| line.iter().any(|c| c.id == o.participant)) {
                out.push((
                    words(&e.name),
                    e.synonyms.iter().map(|s| words(s)).collect(),
                    e.id.clone(),
                ));
            }
        }
    }
    out
}

/// The attribute (derived value, end) a question names. Without its class,
/// the one class that has it is added: the question is then said with it.
fn attribute(
    subject: &Subject,
    read: &Read,
    name: &mut String,
    owner: &mut Option<String>,
) -> Result<String, Stop> {
    let at = position(read, name);
    if let Some(o) = owner {
        let c = class(subject, read, o)?;
        let all = features(subject, &c.id);
        if let Some((n, _, id)) = all
            .iter()
            .find(|f| f.0 == *name)
            .or_else(|| all.iter().find(|f| f.1.contains(name)))
        {
            *name = n.clone();
            return Ok(id.clone());
        }
        let names: Vec<String> = all.into_iter().map(|f| f.0).collect();
        let message = format!("a {o} has no {name}; it has the {}", listed(&names));
        return Err(unknown(at, name, message, names).into());
    }
    // Where it is declared: a kind of the class has it too, without being
    // named.
    let mut has: Vec<(String, String, String)> = Vec::new();
    let mut names = Vec::new();
    for c in &subject.all.classes {
        for (n, others, id) in features(subject, &c.id) {
            if (n == *name || others.contains(name)) && !has.iter().any(|h| h.2 == id) {
                has.push((c.name.clone(), n.clone(), id));
            }
            names.push(n);
        }
    }
    match has.as_slice() {
        [(o, n, id)] => {
            *owner = Some(o.clone());
            *name = n.clone();
            Ok(id.clone())
        }
        [] => Err(unknown(
            at,
            name,
            format!("no class has the attribute {name}"),
            names,
        )
        .into()),
        many => {
            let of: Vec<String> = many
                .iter()
                .map(|h| format!("the {} of a {}", h.1, h.0))
                .collect();
            Err(error(at, format!("say of which class: {}", listed(&of))).into())
        }
    }
}

/// The machine an event is of. Without the class, the one class whose
/// machine has the event.
fn event<'s>(
    subject: &'s Subject,
    read: &Read,
    name: &str,
    owner: &mut Option<String>,
) -> Result<(&'s Class, &'s StateMachine), Stop> {
    let at = position(read, name);
    let wanted = camel(&split(name));
    let events = |m: &StateMachine| -> BTreeSet<String> {
        let on = m.transitions.iter().filter(|t| !t.completion);
        on.map(|t| words(&t.event.name)).collect()
    };
    let mut candidates: Vec<(&Class, &StateMachine)> = subject
        .all
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref().map(|m| (c, m)))
        .collect();
    if let Some(o) = owner {
        let c = class(subject, read, o)?;
        candidates.retain(|(k, _)| k.id == c.id);
        if candidates.is_empty() {
            return Err(error(
                position(read, o),
                format!("a {} has no state machine, so no events", c.name),
            )
            .into());
        }
    }
    let known: Vec<String> = candidates.iter().flat_map(|(_, m)| events(m)).collect();
    let has = |t: &Transition| !t.completion && t.event.name == wanted;
    candidates.retain(|(_, m)| m.transitions.iter().any(has));
    match candidates.as_slice() {
        [(c, m)] => {
            *owner = Some(c.name.clone());
            Ok((c, m))
        }
        [] => {
            let message = if known.is_empty() {
                "the model has no events".to_string()
            } else {
                format!("there is no event {name}; there are {}", listed(&known))
            };
            Err(unknown(at, name, message, known).into())
        }
        many => {
            let of: Vec<String> = many
                .iter()
                .map(|(c, _)| format!("the event {name} of a {}", c.name))
                .collect();
            Err(error(at, format!("say of which class: {}", listed(&of))).into())
        }
    }
}

/// The elements around references, each once, in the order written.
fn elements(
    subject: &Subject,
    refs: impl Iterator<Item = (Reference, Option<String>)>,
    pick: &dyn Fn(&Reference) -> Option<String>,
) -> Vec<(String, Option<String>)> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (r, via) in refs {
        let Some(id) = pick(&r) else { continue };
        match out.iter_mut().find(|o| o.0 == id) {
            // Read itself as well: no need to say through what.
            Some(o) if via.is_none() => o.1 = None,
            Some(_) => {}
            None => out.push((id, via)),
        }
    }
    out.sort_by_key(|(id, _)| subject.place(id));
    out
}

/// `Which rules read …?`: the rules whose condition reads it, itself or
/// through a derived value or an operation.
fn read_by_rules(subject: &Subject, id: &str, hidden: &mut Hidden) -> Vec<Finding> {
    let rules: BTreeSet<&str> = subject
        .all
        .classes
        .iter()
        .flat_map(|c| c.invariants.iter().map(|i| i.id.as_str()))
        .collect();
    let all = references(subject);
    let around = elements(subject, readers(subject, &all, id).into_iter(), &|r| {
        r.within
            .iter()
            .find(|w| rules.contains(w.as_str()))
            .cloned()
    });
    around
        .into_iter()
        .filter_map(|(rule, via)| match via {
            Some(v) => Some(Finding::Indirect {
                via: name_words(&v),
                quotes: quote(subject, &rule, hidden).into_iter().collect(),
            }),
            None => sentence(subject, &rule, hidden),
        })
        .collect()
}

/// `Which transitions set …?`: those with an effect, a list update or a
/// call whose target it is.
fn setters(subject: &Subject, id: &str, hidden: &mut Hidden) -> Vec<Finding> {
    let all = references(subject);
    let sets = all
        .into_iter()
        .filter(|r| {
            r.to == id
                && r.feature == "target"
                && ["Assignment", "ListUpdate", "Call"].contains(&r.class.as_str())
        })
        .map(|r| (r, None));
    elements(subject, sets, &|r| r.within.first().cloned())
        .into_iter()
        .filter_map(|(t, _)| sentence(subject, &t, hidden))
        .collect()
}

/// `Where is … used?`: every sentence that names the element, but its own.
fn uses(
    subject: &Subject,
    read: &Read,
    sort: &mut Option<String>,
    name: &mut String,
    owner: &mut Option<String>,
    hidden: &mut Hidden,
) -> Result<Vec<Finding>, Stop> {
    // `the event count` is an attribute when no event is named so.
    if let Some(s) = sort.as_ref().filter(|s| *s != "rule") {
        let whole = format!("{s} {name}");
        let is = subject
            .all
            .classes
            .iter()
            .flat_map(|c| features(subject, &c.id))
            .any(|f| f.0 == whole);
        if is && named(subject, read, sort, name, owner).is_err() {
            *name = whole;
            *sort = None;
        }
    }
    let ids = named(subject, read, sort, name, owner)?;
    let all = references(subject);
    let around = elements(
        subject,
        all.into_iter()
            .filter(|r| ids.contains(&r.to))
            .map(|r| (r, None)),
        &|r| r.within.first().filter(|w| !ids.contains(w)).cloned(),
    );
    let mut places: Vec<String> = around.into_iter().map(|(id, _)| id).collect();
    if sort.as_deref() == Some("event") {
        // The transitions on the event, and the rights to it.
        places = event_uses(
            subject,
            owner.as_deref().unwrap_or(""),
            &camel(&split(name)),
        );
    }
    Ok(places
        .iter()
        .filter_map(|id| sentence(subject, id, hidden))
        .collect())
}

fn event_uses(subject: &Subject, class: &str, event: &str) -> Vec<String> {
    let machine = subject.class(class).and_then(|c| c.statemachine.as_ref());
    let transitions = machine
        .iter()
        .flat_map(|m| &m.transitions)
        .filter(|t| !t.completion && t.event.name == event)
        .map(|t| t.id.clone());
    let rights = subject
        .all
        .rights
        .iter()
        .filter(|r| r.class.as_deref() == Some(class) && r.actions.iter().any(|a| a == event))
        .map(|r| r.id.clone());
    transitions.chain(rights).collect()
}

/// The ids of the element a question names: one, or the one of a class.
fn named(
    subject: &Subject,
    read: &Read,
    sort: &Option<String>,
    name: &mut String,
    owner: &mut Option<String>,
) -> Result<Vec<String>, Stop> {
    let at = position(read, name);
    let m = &subject.all;
    let one = |what: &str, all: Vec<(String, String)>| -> Result<Vec<String>, Stop> {
        let ids: Vec<String> = all
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, id)| id.clone())
            .collect();
        if !ids.is_empty() {
            return Ok(ids);
        }
        let names: Vec<String> = all.into_iter().map(|(n, _)| n).collect();
        let message = format!("there is no {what} {name}; there are {}", listed(&names));
        Err(unknown(at, name, message, names).into())
    };
    match sort.as_deref() {
        Some("operation") => one(
            "operation",
            m.operations
                .iter()
                .map(|o| (words(&o.name), o.id.clone()))
                .collect(),
        ),
        Some("query") => one(
            "query",
            m.queries
                .iter()
                .map(|q| (words(&q.name), q.id.clone()))
                .collect(),
        ),
        Some("event") => {
            event(subject, read, name, owner)?;
            Ok(Vec::new())
        }
        Some(_) => {
            let of = match owner {
                Some(o) => Some(class(subject, read, o)?.id.clone()),
                None => None,
            };
            one(
                "rule",
                m.classes
                    .iter()
                    .filter(|c| of.as_ref().is_none_or(|o| *o == c.id))
                    .flat_map(|c| &c.invariants)
                    .map(|i| (words(&i.name), i.id.clone()))
                    .collect(),
            )
        }
        None if name.starts_with(|c: char| c.is_ascii_uppercase()) => {
            capitalised(subject, read, name, owner)
        }
        None => Ok(vec![attribute(subject, read, name, owner)?]),
    }
}

/// Everything a name with a capital letter may be: a class, an
/// enumeration, one of its values, a state, a state machine, an
/// association, an actor, an object, a kind of text.
fn capitals(m: &Model) -> Vec<(String, Option<String>, String)> {
    let mut out = Vec::new();
    let mut top = |name: &str, id: &str| out.push((name.to_string(), None, id.to_string()));
    m.classes.iter().for_each(|c| top(&c.name, &c.id));
    m.enums.iter().for_each(|e| top(&e.name, &e.id));
    m.associations.iter().for_each(|a| top(&a.name, &a.id));
    m.actors.iter().for_each(|a| top(&a.name, &a.id));
    m.formats.iter().for_each(|f| top(&f.name, &f.id));
    m.declared.iter().for_each(|d| top(&d.name, &d.id));
    m.instances.iter().for_each(|i| top(&i.name, &i.name));
    for e in &m.enums {
        for l in &e.literals {
            out.push((l.name.clone(), Some(e.name.clone()), l.id.clone()));
        }
    }
    for c in &m.classes {
        for s in c.statemachine.iter().flat_map(|m| &m.states) {
            out.push((s.name.clone(), Some(c.name.clone()), s.id.clone()));
        }
    }
    out
}

fn capitalised(
    subject: &Subject,
    read: &Read,
    name: &mut String,
    owner: &mut Option<String>,
) -> Result<Vec<String>, Stop> {
    let at = position(read, name);
    let all = capitals(&subject.all);
    if let Some(c) = class_in(&subject.all, name) {
        *name = c.name.clone();
    }
    let mut is: Vec<&(String, Option<String>, String)> =
        all.iter().filter(|x| x.0 == *name).collect();
    if is.is_empty() {
        let names: Vec<String> = all.iter().map(|x| x.0.clone()).collect();
        return Err(unknown(at, name, format!("the model names no {name}"), names).into());
    }
    if let Some(o) = owner {
        is.retain(|x| x.1.as_deref() == Some(o.as_str()));
        if is.is_empty() {
            return Err(error(at, format!("{o} has no value and no state {name}")).into());
        }
    }
    match is.as_slice() {
        [x] => Ok(vec![x.2.clone()]),
        many => {
            let of: Vec<String> = many
                .iter()
                .map(|x| match &x.1 {
                    Some(o) => format!("{} of {} {o}", x.0, qed_model::naming::article(o, false)),
                    None => x.0.clone(),
                })
                .collect();
            Err(error(at, format!("say which: {}", listed(&of))).into())
        }
    }
}

/// `What refuses the event …?`: the states it is not allowed in, those
/// where every transition on it has a condition, the operations it calls
/// that may refuse, and its parameters outside their ranges. (That no rule
/// breaks is the gate's to prove, so no event is refused for one.)
fn refusals(
    subject: &Subject,
    machine: &StateMachine,
    event: &str,
    hidden: &mut Hidden,
) -> Vec<Finding> {
    // An object is in a state that holds no others, and takes the
    // transitions of the states around it too.
    let machine = &qed_model::nested::flat(machine);
    let on: Vec<&Transition> = machine
        .transitions
        .iter()
        .filter(|t| t.event.name == event)
        .collect();
    let from =
        |s: &str| -> Vec<&Transition> { on.iter().filter(|t| t.source == s).copied().collect() };
    let mut out = Vec::new();
    let states: Vec<String> = machine
        .states
        .iter()
        .filter(|s| from(&s.id).is_empty())
        .map(|s| s.name.clone())
        .collect();
    if !states.is_empty() {
        out.push(Finding::Forbidden { states });
    }
    // Each transition is quoted once.
    let mut quoted = BTreeSet::new();
    let mut quotes = |ts: &[&Transition], hidden: &mut Hidden| -> Vec<Quote> {
        ts.iter()
            .map(|t| qed_model::nested::written(&t.id).0.to_string())
            .filter(|id| quoted.insert(id.clone()))
            .filter_map(|id| quote(subject, &id, hidden))
            .collect()
    };
    for s in &machine.states {
        let ts = from(&s.id);
        if !ts.is_empty() && ts.iter().all(|t| t.guard.is_some()) {
            out.push(Finding::Conditional {
                state: s.name.clone(),
                quotes: quotes(&ts, hidden),
            });
        }
    }
    let calls: Vec<&Transition> = on
        .iter()
        .filter(|t| t.calls.iter().any(|c| c.refuse))
        .copied()
        .collect();
    if !calls.is_empty() {
        out.push(Finding::Refused {
            reason: "operation refuses".into(),
            quotes: quotes(&calls, hidden),
        });
    }
    let mut seen = BTreeSet::new();
    for t in &on {
        for p in &t.event.params {
            if (p.range.is_some() || p.length.is_some()) && seen.insert(p.name.clone()) {
                out.push(Finding::OutOfRange {
                    parameter: words(&p.name),
                    quotes: quotes(&[t], hidden),
                });
            }
        }
    }
    out
}

/// The actors that are a kind of `id`, itself first, each with whether it
/// is another.
fn kinds_of<'s>(subject: &'s Subject, id: &str) -> Vec<&'s qed_model::ir::Actor> {
    let general = |mut a: &'s qed_model::ir::Actor| {
        // At most as many steps as actors, so a circle ends.
        for _ in 0..=subject.all.actors.len() {
            if a.id == id {
                return true;
            }
            match a
                .general
                .as_ref()
                .and_then(|g| subject.all.actors.iter().find(|x| x.id == *g))
            {
                Some(g) => a = g,
                None => return false,
            }
        }
        false
    };
    let mut out: Vec<_> = subject.all.actors.iter().filter(|a| general(a)).collect();
    out.sort_by_key(|a| a.id != id);
    out
}

/// `Who may …?`: the actors with the right, and those that have it as a
/// kind of one.
fn permissions(
    subject: &Subject,
    read: &Read,
    action: &mut String,
    owner: &mut Option<String>,
    query: &mut Option<String>,
    hidden: &mut Hidden,
) -> Result<Vec<Finding>, Stop> {
    let m = &subject.all;
    let rights: Vec<&qed_model::ir::Right> = if let Some(q) = query {
        let Some(id) = m
            .queries
            .iter()
            .find(|x| words(&x.name) == *q)
            .map(|x| x.id.clone())
        else {
            let names: Vec<String> = m.queries.iter().map(|x| words(&x.name)).collect();
            let message = format!("there is no query {q}; there are {}", listed(&names));
            return Err(unknown(position(read, q), q, message, names).into());
        };
        m.rights
            .iter()
            .filter(|r| r.query.as_ref() == Some(&id))
            .collect()
    } else {
        let o = owner.get_or_insert_default();
        let c = class(subject, read, o)?;
        let wanted = camel(&split(action));
        let events: BTreeSet<String> = c
            .statemachine
            .iter()
            .flat_map(|m| &m.transitions)
            .filter(|t| !t.completion)
            .map(|t| t.event.name.clone())
            .collect();
        if !ACTIONS.contains(&wanted.as_str()) && !events.contains(&wanted) {
            let names: Vec<String> = ACTIONS
                .iter()
                .map(|a| (*a).to_string())
                .chain(events.iter().map(|e| words(e)))
                .collect();
            let message = format!(
                "{action} is no action on a {}: they are {}",
                c.name,
                listed(&names)
            );
            return Err(unknown(position(read, action), action, message, names).into());
        }
        let line: Vec<&str> = subject
            .lineage(&c.id)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        m.rights
            .iter()
            .filter(|r| {
                r.class.as_deref().is_some_and(|c| line.contains(&c))
                    && r.actions.iter().any(|a| camel(&split(a)) == wanted)
            })
            .collect()
    };
    let mut out = Vec::new();
    for r in rights {
        for a in kinds_of(subject, &r.actor) {
            let itself = a.id == r.actor;
            let from = if itself { &r.id } else { &a.id };
            out.push(Finding::Permission {
                actor: a.name.clone(),
                general: (!itself).then(|| last_segment(&r.actor).to_string()),
                quotes: quote(subject, from, hidden).into_iter().collect(),
            });
        }
    }
    Ok(out)
}

/// `What may an … do?`: its rights, then those of the actors it is a kind
/// of.
fn rights(
    subject: &Subject,
    read: &Read,
    actor: &str,
    hidden: &mut Hidden,
) -> Result<(Vec<Finding>, usize), Stop> {
    let m = &subject.all;
    let Some(a) = m.actors.iter().find(|a| a.name == actor) else {
        let names: Vec<String> = m.actors.iter().map(|a| a.name.clone()).collect();
        let message = format!("there is no actor {actor}; there are {}", listed(&names));
        return Err(unknown(position(read, actor), actor, message, names).into());
    };
    let mut out = Vec::new();
    // Its own first, then its general's, and so on.
    let mut line = vec![a];
    while let Some(g) = line
        .last()
        .and_then(|x| x.general.as_ref())
        .and_then(|g| m.actors.iter().find(|x| x.id == *g))
        .filter(|g| !line.iter().any(|x| x.id == g.id))
    {
        line.push(g);
    }
    let mut n = 0;
    for from in line {
        let quotes: Vec<Quote> = m
            .rights
            .iter()
            .filter(|r| r.actor == from.id)
            .filter_map(|r| quote(subject, &r.id, hidden))
            .collect();
        n += quotes.len();
        if !quotes.is_empty() {
            out.push(Finding::Permission {
                actor: a.name.clone(),
                general: (from.id != a.id).then(|| from.name.clone()),
                quotes,
            });
        }
    }
    Ok((out, n))
}
