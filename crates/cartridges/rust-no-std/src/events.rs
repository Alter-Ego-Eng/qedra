//! Rules, bindings and events of each class.

use super::*;

impl<'a> Core<'a> {
    /// `rules_hold`: whether the ranges and rules of the model hold.
    pub(super) fn rules_hold(&self, c: &BoundedClass<'_>) -> Result<Vec<Item>, CartridgeError> {
        let function = |body| {
            vec![
                Item::Blank,
                function(
                    Some("Whether the ranges and rules of the model hold.".into()),
                    &["#[must_use]"],
                    "pub fn rules_hold",
                    vec!["&self".into()],
                    Some("bool".into()),
                    body,
                ),
            ]
        };
        let mut checks: Vec<(String, String)> = Vec::new();
        for v in &c.values {
            let Kind::IntKind { range: r } = &v.kind else {
                continue;
            };
            let (lo, hi) = (storage(r).min, storage(r).max);
            let x = if v.capacity.is_some() {
                "x".to_string()
            } else {
                local(&v.attr.name)
            };
            let check = match (r.min > lo, r.max < hi) {
                (true, true) => format!("({}..={}).contains(&{x})", int(r.min), int(r.max)),
                (true, false) => format!("{x} >= {}", int(r.min)),
                (false, true) => format!("{x} <= {}", int(r.max)),
                (false, false) => continue,
            };
            let check = if v.capacity.is_some() {
                format!("self.{}.all_int(|x| {check})", ident(&snake(&v.attr.name)))
            } else {
                check
            };
            checks.push((
                check,
                format!(
                    "{}: from {} to {}",
                    v.attr.id,
                    words_num(r.min),
                    words_num(r.max)
                ),
            ));
        }
        for inv in &c.class.invariants {
            let (text, t, _) = self.expr(c, None, &inv.id, &lower(&inv.expr), "self")?;
            if t != Ty::Bool {
                return Err(unsupported(&inv.id, "a rule is a true/false condition"));
            }
            checks.push((text, format!("{}: rule \"{}\"", inv.id, words(&inv.name))));
        }
        if checks.is_empty() {
            return Ok(function(vec![line("true")]));
        }
        // Integer values read by the checks.
        let mut exprs: Vec<Value> = Vec::new();
        for v in &c.values {
            if let (Kind::IntKind { range: r }, None) = (&v.kind, v.capacity) {
                let (lo, hi) = (storage(r).min, storage(r).max);
                if r.min > lo || r.max < hi {
                    exprs.push(Value::Field {
                        attribute: v.attr.id.clone(),
                    });
                }
            }
        }
        exprs.extend(c.class.invariants.iter().map(|i| lower(&i.expr)));
        let refs: Vec<&Value> = exprs.iter().collect();
        let mut body = lines(&self.bindings(c, &refs, "self"), 8);
        body.push(line("let mut holds = true;"));
        for (check, note) in checks {
            body.push(comment(note));
            body.push(assign("holds", "&=", check));
        }
        body.push(line("holds"));
        Ok(function(body))
    }

    pub(super) fn param_type(&self, k: &Kind) -> String {
        match k {
            Kind::IntKind { .. } => "i32".to_string(),
            other => rust_type(self.model, other),
        }
    }

    pub(super) fn event(
        &self,
        c: &BoundedClass<'_>,
        e: &Event<'_>,
        p: &Procedure,
    ) -> Result<Vec<Item>, CartridgeError> {
        let m = c.machine.unwrap();
        let state = format!("self.{}", ident(&snake(&m.name)));
        let mut text = format!("The event `{}`.", words(&e.name));
        for t in &e.transitions {
            text.push_str(&format!("\n\n- `{}`", t.id));
            if let Some(d) = &t.description {
                text.push(':');
                for line in doc::lines(d) {
                    text.push_str(&format!("\n  {line}"));
                }
            }
        }
        let ranged: Vec<String> = p
            .arguments
            .iter()
            .filter_map(|a| {
                a.range.as_ref().map(|r| {
                    format!(
                        "the {} is from {} to {}",
                        words(&a.name),
                        words_num(r.min),
                        words_num(r.max)
                    )
                })
            })
            .collect();
        text.push_str("\n\n# Errors\n\nThe object is unchanged, and the event refused with:");
        if !ranged.is_empty() {
            text.push_str(&format!(
                "\n- `Refusal::{}` unless {};",
                refusal_name(Outcome::OutOfRange),
                ranged.join("; ")
            ));
        }
        text.push_str(&format!(
            "\n- `Refusal::{}` in a state without a transition on it;",
            refusal_name(Outcome::NotAllowed)
        ));
        let why = match (!p.refused.is_empty(), p.calls_refuse) {
            (true, true) => {
                Some("when none of its conditions holds, or an operation it calls refuses")
            }
            (true, false) => Some("when none of its conditions holds"),
            (false, true) => Some("when an operation it calls refuses"),
            (false, false) => None,
        };
        if let Some(why) = why {
            text.push_str(&format!(
                "\n- `Refusal::{}` {why};",
                refusal_name(Outcome::Refused)
            ));
        }
        text.push_str(&format!(
            "\n- `Refusal::{}` if its result would break a rule.",
            refusal_name(Outcome::RuleBroken)
        ));
        let mut params = vec!["&mut self".to_string()];
        for (a, k) in p.arguments.iter().zip(&e.kinds) {
            let name = local(&a.name);
            let name = if a.read { name } else { format!("_{name}") };
            params.push(format!("{name}: {}", self.param_type(k)));
        }
        let bridge = |op: &str| {
            self.bridges
                .iter()
                .any(|b| b.op.id == op && b.op.cases.is_empty())
        };
        if p.branches
            .iter()
            .any(|b| b.calls.iter().any(|call| bridge(&call.operation)))
        {
            params.push("library: &impl Library".to_string());
        }
        let mut body = Vec::new();
        for a in &p.arguments {
            let Some(r) = &a.range else { continue };
            body.extend(chain(
                vec![(
                    vec![format!(
                        "!({}..={}).contains(&{})",
                        int(r.min),
                        int(r.max),
                        local(&a.name)
                    )],
                    vec![line(format!(
                        "return Err(Refusal::{});",
                        refusal_name(Outcome::OutOfRange)
                    ))],
                )],
                None,
            ));
        }
        let exprs: Vec<&Value> = p.branches.iter().flat_map(procedure::reads).collect();
        body.extend(lines(&self.bindings(c, &exprs, "self"), 8));
        body.push(line("let mut next = *self;"));
        let mut branches = Vec::new();
        for b in &p.branches {
            let id = &b.transition;
            let in_source = format!("{state} == {}", self.state_literal(c, &b.source));
            let conditions = match (&b.condition, b.guarded) {
                (Some(g), true) => {
                    let (text, gt, prec) = self.expr(c, Some(e), id, g, "self")?;
                    if gt != Ty::Bool {
                        return Err(unsupported(id, "a condition is true or false"));
                    }
                    let g = if prec >= AND {
                        text
                    } else {
                        format!("({text})")
                    };
                    let mut parts = vec![in_source];
                    parts.extend(and_parts(&g).into_iter().map(str::to_string));
                    parts
                }
                _ => vec![in_source],
            };
            let mut then = vec![comment(id.clone())];
            // The state first: the effects after it are then the same in
            // transitions that differ only in their target, and the
            // compiler shares them (effects read `self`, never the state
            // of `next`).
            then.push(line(format!(
                "next.{} = {};",
                ident(&snake(&m.name)),
                self.state_literal(c, &b.target)
            )));
            for a in &b.writes {
                let v = c
                    .values
                    .iter()
                    .find(|v| v.attr.id == a.attribute)
                    .ok_or_else(|| unsupported(id, format!("{} is not stored", a.attribute)))?;
                let field = ident(&snake(&v.attr.name));
                let value = match (&a.value, &v.kind) {
                    (Value::Constant { value }, Kind::IntKind { .. }) => int(*value),
                    _ => {
                        let (text, vt, _) = self.expr(c, Some(e), id, &a.value, "self")?;
                        if vt != ty(&v.kind) {
                            return Err(unsupported(
                                id,
                                "the value does not have the attribute's type",
                            ));
                        }
                        if vt == Ty::Int {
                            format!("fit({text})?")
                        } else {
                            text
                        }
                    }
                };
                then.push(assign(format!("next.{field}"), "=", value));
            }
            for call in &b.calls {
                then.extend(lines(&self.call(c, e, id, call)?, 12));
            }
            for u in &b.updates {
                let v = c
                    .values
                    .iter()
                    .find(|v| v.attr.id == u.list && v.capacity.is_some())
                    .ok_or_else(|| unsupported(id, format!("{} is not a list", u.list)))?;
                let field = ident(&snake(&v.attr.name));
                match &u.value {
                    None => then.push(line(format!("next.{field}.clear();"))),
                    Some(x) => {
                        let value = match (x, &v.kind) {
                            (Value::Constant { value }, Kind::IntKind { .. }) => int(*value),
                            _ => {
                                let (text, vt, _) = self.expr(c, Some(e), id, x, "self")?;
                                if vt != ty(&v.kind) {
                                    return Err(unsupported(
                                        id,
                                        "the value does not have the type of the list's elements",
                                    ));
                                }
                                if vt == Ty::Int {
                                    format!("fit({text})?")
                                } else {
                                    text
                                }
                            }
                        };
                        then.push(wrapped(format!("next.{field}.push("), value, ")?;"));
                    }
                }
            }
            branches.push((conditions, then));
        }
        for source in &p.refused {
            branches.push((
                vec![format!("{state} == {}", self.state_literal(c, source))],
                vec![
                    comment(format!(
                        "{} in {}: no condition holds",
                        words(&e.name),
                        c.state_name(source)
                    )),
                    line(format!(
                        "return Err(Refusal::{});",
                        refusal_name(Outcome::Refused)
                    )),
                ],
            ));
        }
        body.extend(chain(
            branches,
            Some(vec![
                comment(format!(
                    "{}: {} is not allowed in this state",
                    m.id,
                    words(&e.name)
                )),
                line(format!(
                    "return Err(Refusal::{});",
                    refusal_name(Outcome::NotAllowed)
                )),
            ]),
        ));
        body.push(line("self.commit(&next)"));
        Ok(vec![
            Item::Blank,
            function(
                Some(text),
                &[],
                format!("pub fn {}", ident(&snake(&e.name))),
                params,
                Some("Result<(), Refusal>".into()),
                body,
            ),
        ])
    }
}
