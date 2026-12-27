//! Importing the OCL of one event: its guards, effects and postconditions.

use super::*;

pub(super) fn import_event(
    old: &Model,
    m: &mut Model,
    class_name: &str,
    event: &str,
    cs: &[&Constraint],
) -> Result<(), String> {
    let ci = m
        .classes
        .iter()
        .position(|k| k.name == class_name)
        .expect("checked");
    let class = &old.classes[ci];
    let line = cs[0].line;
    let sm = class
        .statemachine
        .as_ref()
        .ok_or_else(|| format!("line {line}: {class_name} has no state machine, so no events"))?;
    if qed_model::nested::is_nested(sm) {
        return Err(format!(
            "line {line}: the state machine of {class_name} has states inside others or actions on entering and leaving them, which its OCL says event by event only: change the events in the model"
        ));
    }
    let decl = cs[0].context.params.clone().unwrap_or_default();
    let old_ts: Vec<&Transition> = sm
        .transitions
        .iter()
        .filter(|t| t.event.name == event)
        .collect();
    let mut params = Vec::new();
    for (n, ty) in &decl {
        let existing = old_ts
            .first()
            .and_then(|t| t.event.params.iter().find(|p| &p.name == n));
        let mut p = match existing {
            Some(p) => p.clone(),
            None => Parameter {
                default_length: false,
                named_kind: None,
                sensitivity: None,
                minimum_length: None,
                fewest: None,
                format: None,
                unit: None,
                decimals: None,
                name: n.clone(),
                r#type: param_type(old, ty)
                    .ok_or_else(|| format!("line {line}: {ty} is not a type of qed"))?,
                range: None,
                length: None,
                capacity: None,
            },
        };
        p.range = None;
        params.push(p);
    }
    let mut posts = Vec::new();
    for c in cs {
        match c.kind.as_str() {
            "pre" => {
                let Some(pi) = c
                    .name
                    .as_deref()
                    .and_then(|n| n.strip_suffix("Range"))
                    .and_then(|n| params.iter().position(|p| p.name == n))
                else {
                    return Err(format!(
                        "line {}: an event's precondition is the range of a parameter (`pre doseRange: dose >= 1 and dose <= 100`)",
                        c.line
                    ));
                };
                let on = X::Name(params[pi].name.clone());
                match bounds(&c.expr, &on) {
                    Some(r) => params[pi].range = Some(r),
                    None => {
                        return Err(format!(
                            "line {}: the range of {} is written `{n} >= MIN and {n} <= MAX` (`>` or `<` for an excluded bound)",
                            c.line,
                            params[pi].name,
                            n = params[pi].name
                        ));
                    }
                }
            }
            _ => posts.push(*c),
        }
    }
    let [post] = posts.as_slice() else {
        return Err(format!(
            "line {line}: the event {event} needs exactly one postcondition, the chain of its transitions"
        ));
    };
    let scope = Scope {
        model: old,
        class: Some(class),
        params: params.iter().map(|p| p.name.clone()).collect(),
        vars: Vec::new(),
        classes: Vec::new(),
        when: When::Before,
        line: post.line,
    };
    let mut branches = Vec::new();
    let mut x = &post.expr;
    while let X::If(c, t, e) = x {
        branches.push((&**c, &**t));
        x = e;
    }
    if branches.is_empty() {
        return scope.refuse(format!(
            "the postcondition of {event} is the chain `if … then … else … endif` of its transitions"
        ));
    }
    // The final else: nothing changes.
    for part in conjuncts(x) {
        let frame = match part {
            X::Bin(op, a, b) if op == "=" => {
                matches!((&**a, &**b), (X::Prop(s1, n1, false), X::Prop(s2, n2, true)) if **s1 == X::SelfRef && **s2 == X::SelfRef && n1 == n2)
            }
            X::Bin(op, a, b) if op == "implies" => {
                state_of(sm, a, true).is_some() && state_of(sm, a, true) == state_of(sm, b, false)
            }
            _ => false,
        };
        if !frame {
            return scope.refuse(
                "the last else of an event's postcondition leaves the object unchanged (self.x = self.x@pre, and the state)",
            );
        }
    }
    let mut new_ts = Vec::new();
    for (k, (cond, then)) in branches.into_iter().enumerate() {
        let parts = conjuncts(cond);
        let source = state_of(sm, parts[0], true).ok_or_else(|| {
            format!(
                "line {}: each condition of {event} starts with self.oclIsInState(STATE)@pre",
                post.line
            )
        })?;
        let guard = and_all(
            parts[1..]
                .iter()
                .map(|p| scope.expr(p))
                .collect::<Result<_, _>>()?,
        );
        let mut target = None;
        let (mut effect, mut updates, mut calls) = (Vec::new(), Vec::new(), Vec::new());
        // The new state and the first `self.x = …` of each attribute are
        // the effects; every other part is the postcondition (`afterwards`).
        let mut given: Vec<&str> = Vec::new();
        let mut afterwards = Vec::new();
        let after = Scope {
            when: When::After,
            vars: Vec::new(),
            classes: Vec::new(),
            params: scope.params.clone(),
            ..scope
        };
        for part in conjuncts(then) {
            if target.is_none()
                && let Some(t) = state_of(sm, part, false)
            {
                target = Some(t);
                continue;
            }
            let effect_of = match part {
                X::Bin(op, lhs, _) if op == "=" => match &**lhs {
                    X::Prop(s, name, false)
                        if **s == X::SelfRef
                            && !given.contains(&name.as_str())
                            && class.attrs.iter().any(|a| &a.name == name) =>
                    {
                        Some(name.as_str())
                    }
                    _ => None,
                },
                _ => None,
            };
            let Some(name) = effect_of else {
                afterwards.push(after.expr(part)?);
                continue;
            };
            given.push(name);
            let X::Bin(_, _, rhs) = part else {
                unreachable!("an equality")
            };
            let a = scope.attr(name)?;
            if matches!(&**rhs, X::Prop(s2, n2, true) if **s2 == X::SelfRef && n2 == name) {
                continue; // unchanged
            }
            let list = a.multiplicity.upper != Some(1);
            match &**rhs {
                X::Collection(k, items) if list && k == "Sequence" && items.is_empty() => {
                    updates.push(ListUpdate {
                        target: a.id.clone(),
                        op: ListOp::Clear,
                        value: None,
                    });
                }
                X::Arrow(_, f, None, args) if list && f == "append" && args.len() == 1 => {
                    // The last value added is the outermost.
                    let (mut from, mut added) = (&**rhs, Vec::new());
                    while let X::Arrow(l, f, None, args) = from
                        && f == "append"
                        && args.len() == 1
                    {
                        added.push(scope.expr(&args[0])?);
                        from = &**l;
                    }
                    let mut update = |op, value| {
                        let target = a.id.clone();
                        updates.push(ListUpdate { target, op, value });
                    };
                    match from {
                        X::Collection(k, items) if k == "Sequence" && items.is_empty() => {
                            update(ListOp::Clear, None);
                        }
                        itself if scope.list(itself)? == a.id => {}
                        _ => return scope.refuse(format!("{name} is appended to itself only")),
                    }
                    for value in added.into_iter().rev() {
                        update(ListOp::Append, Some(value));
                    }
                }
                // `set the X to (the result of …)`: a call as a value, which
                // OCL writes as a bridge call is; the model read says which.
                X::Apply(path, _)
                    if old_ts.iter().any(|t| {
                        t.effect.iter().any(|e| {
                            e.target == a.id
                                && matches!(&e.value, Expr::Invoke { operation, .. }
                                if old.operations.iter().any(|o| {
                                    &o.id == operation && Some(&o.name) == path.last()
                                }))
                        })
                    }) =>
                {
                    effect.push(Assignment {
                        target: a.id.clone(),
                        value: scope.expr(rhs)?,
                    })
                }
                X::Apply(path, args) => {
                    let op_name = path.last().expect("a path has a name");
                    if path.len() == 2 && path[0] != old.name {
                        return scope.refuse(format!("{} is not this model's", path.join("::")));
                    }
                    let o = old
                        .operations
                        .iter()
                        .find(|o| &o.name == op_name)
                        .ok_or_else(|| format!("line {}: no operation {op_name}", post.line))?;
                    calls.push(Call {
                        target: a.id.clone(),
                        operation: o.id.clone(),
                        args: args
                            .iter()
                            .map(|x| scope.arg(x))
                            .collect::<Result<_, _>>()?,
                        refuse: o.refuses,
                    });
                }
                other if !list => effect.push(Assignment {
                    target: a.id.clone(),
                    value: scope.expr(other)?,
                }),
                _ => {
                    return scope.refuse(format!(
                        "{name} is a list: it is cleared (Sequence{{}}) or appended to (self.{name}@pre->append(v))"
                    ));
                }
            }
        }
        let target = target.ok_or_else(|| {
            format!(
                "line {}: branch {} of {event} names no new state (self.oclIsInState(STATE))",
                post.line,
                k + 1
            )
        })?;
        // The transition this one replaces: its description, and the order
        // of its effects (OCL's conjunction has none; all effects read the
        // values from before the event, so the order does not change them).
        let replaced = old_ts
            .iter()
            .filter(|t| t.source == source && t.target == target)
            .nth(
                new_ts
                    .iter()
                    .filter(|t: &&Transition| t.source == source && t.target == target)
                    .count(),
            );
        let description = replaced.and_then(|t| t.description.clone());
        if let Some(r) = replaced {
            let place = |id: &str, ids: Vec<&String>| {
                ids.iter().position(|x| *x == id).unwrap_or(usize::MAX)
            };
            effect.sort_by_key(|x| place(&x.target, r.effect.iter().map(|y| &y.target).collect()));
            updates
                .sort_by_key(|x| place(&x.target, r.updates.iter().map(|y| &y.target).collect()));
            calls.sort_by_key(|x| place(&x.target, r.calls.iter().map(|y| &y.target).collect()));
        }
        new_ts.push(Transition {
            id: format!(
                "{}[{}->{} on {event}]",
                sm.id,
                qed_model::tuml::names::last_segment(&source),
                qed_model::tuml::names::last_segment(&target)
            ),
            after: None,
            stays: false,
            completion: false,
            source,
            target,
            event: Event {
                name: event.to_string(),
                params: params.clone(),
            },
            guard,
            effect,
            description,
            updates,
            calls,
            afterwards: and_all(afterwards),
        });
    }
    let sm = m.classes[ci].statemachine.as_mut().expect("checked");
    let slots: Vec<usize> = (0..sm.transitions.len())
        .filter(|&k| sm.transitions[k].event.name == event)
        .collect();
    if slots.len() == new_ts.len() {
        // As many transitions as before: each keeps its place.
        for (k, t) in slots.into_iter().zip(new_ts) {
            sm.transitions[k] = t;
        }
    } else {
        let at = slots.first().copied().unwrap_or(sm.transitions.len());
        sm.transitions.retain(|t| t.event.name != event);
        for (k, t) in new_ts.into_iter().enumerate() {
            sm.transitions.insert(at + k, t);
        }
    }
    Ok(())
}
