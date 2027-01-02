//! The methods of each class: rules, events and their transitions.

use super::*;

pub(super) fn gen_impl(view: &View<'_>, c: &ClassView<'_>) -> Result<String, CartridgeError> {
    let mut s = format!("\nimpl {} {{\n", c.name);
    // new
    s.push_str(&format!(
        "    /// A new {}{}.\n",
        c.class.name,
        if c.machine.is_some() {
            ", in its initial state"
        } else {
            ""
        }
    ));
    s.push_str(&layout::signature(
        4,
        "pub fn new",
        &[
            "id: Uuid".to_string(),
            format!(
                "{}: {}",
                if c.editable().next().is_none() {
                    "_new"
                } else {
                    "new"
                },
                c.new_name()
            ),
        ],
        " -> Self",
    ));
    let mut inits = Vec::new();
    for f in &c.fields {
        inits.push(match f.role {
            Role::Key => "id".to_string(),
            Role::State => {
                let (m, en) = c.machine.as_ref().unwrap();
                let initial = m
                    .states
                    .iter()
                    .find(|st| st.id == m.initial)
                    .ok_or_else(|| {
                        unsupported(&m.id, "the initial state is not one of the states")
                    })?;
                format!("{}: {en}::{}", f.ident, rust::pascal(&initial.name))
            }
            Role::Plain => match initial_value(view, c, f)? {
                Some((value, false)) => format!("{0}: new.{0}.unwrap_or({value})", f.ident),
                // An empty text is the default (clippy's
                // `unwrap_or_default`).
                Some((value, true)) if value == "\"\".to_string()" => {
                    format!("{0}: new.{0}.unwrap_or_default()", f.ident)
                }
                Some((value, true)) => {
                    let given = Doc::atom("new")
                        .field(f.ident.clone())
                        .method("unwrap_or_else", vec![Doc::closure("||", Doc::atom(value))]);
                    rust_layout::field(12, &f.ident, &given)
                }
                None => format!("{}: new.{}", f.ident, f.ident),
            },
        });
    }
    s.push_str(&format!(
        "        {}\n    }}\n",
        layout::struct_lit(8, &c.name, &inits)
    ));

    // apply
    let editable: Vec<&Field<'_>> = c.editable().collect();
    s.push_str("\n    /// Apply the changes of an update.\n");
    let changes = if editable.is_empty() {
        "_changes"
    } else {
        "changes"
    };
    let signature = layout::signature(
        4,
        "pub fn apply",
        &[
            "&mut self".to_string(),
            format!("{changes}: {}", c.changes_name()),
        ],
        "",
    );
    if editable.is_empty() {
        // Nothing to change: an empty body, `{}` as rustfmt writes it.
        s.push_str(signature.trim_end_matches('\n'));
        s.push_str("}\n");
    } else {
        s.push_str(&signature);
    }
    for f in &editable {
        s.push_str(&format!(
            "        if let Some(value) = changes.{} {{\n            self.{} = value;\n        }}\n",
            f.ident, f.ident
        ));
    }
    if !editable.is_empty() {
        s.push_str("    }\n");
    }

    // violations
    s.push_str("\n    /// The rules of the model that do not hold for this object.\n");
    s.push_str("    pub fn violations(&self) -> Vec<Violation> {\n");
    let ranged: Vec<(&Field<'_>, &Attribute, &Range)> = c
        .fields
        .iter()
        .filter_map(|f| {
            let a = f.attr?;
            Some((f, a, a.range.as_ref()?))
        })
        .collect();
    // Sizes: the most values of a list, the most characters of a text.
    let sized: Vec<(&Field<'_>, &Attribute)> = c
        .fields
        .iter()
        .filter_map(|f| {
            let a = f.attr?;
            (f.column.max_elements.is_some()
                || f.column.max_length.is_some()
                || a.minimum_length.is_some()
                || a.format.is_some())
            .then_some((f, a))
        })
        .collect();
    // A class whose objects belong to one of two owners (`A Load belongs to
    // a Floor or a Wall.`): exactly one of the owners' keys is set.
    let owners: Vec<&Field<'_>> = c
        .table
        .owner_columns
        .iter()
        .filter_map(|n| c.fields.iter().find(|f| &f.column.name == n))
        .collect();
    let local_rules = c.rules.iter().any(|r| !reads_linked(&r.expr));
    if !local_rules && ranged.is_empty() && sized.is_empty() && owners.is_empty() {
        s.push_str("        Vec::new()\n    }\n");
    } else {
        s.push_str("        let mut violations = Vec::new();\n");
        for (f, a) in &sized {
            let mut checks = Vec::new();
            if let Some(n) = f.column.max_elements {
                checks.push((
                    format!("self.{}.len() > {n}", f.ident),
                    format!("the {} must hold at most {n} values", tuml_words(&a.name)),
                ));
                let k = a.multiplicity.lower;
                if k > 0 {
                    checks.push((
                        format!("self.{}.len() < {k}", f.ident),
                        format!(
                            "the {} must hold at least {k} value{}",
                            tuml_words(&a.name),
                            if k == 1 { "" } else { "s" }
                        ),
                    ));
                }
            }
            if let Some(n) = f.column.max_length {
                let cond = match (f.column.max_elements.is_some(), f.column.nullable) {
                    (true, _) => {
                        format!("self.{}.iter().any(|v| v.chars().count() > {n})", f.ident)
                    }
                    // A let chain: rustfmt keeps it on one line when it fits.
                    (false, true) => {
                        format!("let Some(v) = &self.{} && v.chars().count() > {n}", f.ident)
                    }
                    (false, false) => format!("self.{}.chars().count() > {n}", f.ident),
                };
                checks.push((
                    cond,
                    format!(
                        "the {} must have at most {n} characters",
                        tuml_words(&a.name)
                    ),
                ));
            }
            // The fewest characters and the format of each text.
            let each = crate::formats::text_checks(
                "v.as_str()",
                a.minimum_length,
                a.format.as_deref(),
                &tuml_words(&a.name),
            );
            for (cond, message) in each {
                let cond = match (f.column.max_elements.is_some(), f.column.nullable) {
                    (true, _) => format!("self.{}.iter().any(|v| {cond})", f.ident),
                    (false, true) => format!("let Some(v) = &self.{} && {cond}", f.ident),
                    (false, false) => {
                        cond.replace("v.as_str()", &format!("self.{}.as_str()", f.ident))
                    }
                };
                checks.push((cond, message));
            }
            for (cond, message) in checks {
                // rustfmt writes a let chain one condition a line.
                match cond.split_once(" && ") {
                    Some((head, rest)) if head.starts_with("let ") => s.push_str(&format!(
                        "        if {head}\n            && {rest}\n        {{\n"
                    )),
                    _ => s.push_str(&format!("        if {cond} {{\n")),
                }
                let call = layout::list(
                    12,
                    "violations.push(Violation::rule(",
                    &[rust::string(&a.id), rust::string(&message)],
                    "));",
                    CALL - "Violation::rule()".len(),
                );
                s.push_str(&format!("            {call}\n        }}\n"));
            }
        }
        for (f, a, r) in &ranged {
            let ty = &a.r#type;
            let field = Doc::atom(format!("self.{}", f.ident));
            let cond = if f.column.max_elements.is_some() {
                let each = Doc::closure("|v|", outside(r, ty, "v", "*v"));
                field.method("iter", vec![]).method("any", vec![each])
            } else if f.column.nullable {
                let each = Doc::closure("|v|", outside(r, ty, "&v", "v"));
                field.method("is_some_and", vec![each])
            } else {
                let value = format!("self.{}", f.ident);
                outside(r, ty, &format!("&{value}"), &value)
            };
            s.push_str(&rust_layout::if_head(8, &cond));
            let call = layout::list(
                12,
                "violations.push(Violation::rule(",
                &[
                    rust::string(&a.id),
                    rust::string(&range_message(&a.name, r)),
                ],
                "));",
                // The whole `Violation::rule(..)` is the argument of `push`.
                CALL - "Violation::rule()".len(),
            );
            s.push_str(&format!("            {call}\n        }}\n"));
        }
        if let [first, second] = owners[..] {
            let set =
                |f: &Field<'_>| Doc::atom(format!("self.{}", f.ident)).method("is_some", vec![]);
            s.push_str(&rust_layout::if_head(
                8,
                &Doc::binary("==", set(first), set(second)),
            ));
            let names: Vec<String> = c
                .class
                .owners
                .iter()
                .map(|o| format!("{} {o}", qed_model::naming::article(o, false)))
                .collect();
            let call = layout::list(
                12,
                "violations.push(Violation::rule(",
                &[
                    rust::string(&c.class.id),
                    rust::string(&format!(
                        "{} {} belongs to exactly one of {}",
                        qed_model::naming::article(&c.class.name, false),
                        c.class.name,
                        names.join(" or ")
                    )),
                ],
                "));",
                CALL - "Violation::rule()".len(),
            );
            s.push_str(&format!("            {call}\n        }}\n"));
        }
        let scope = ClassScope {
            links: &[],
            view,
            class: c,
            params: &[],
        };
        for r in c.rules.iter().filter(|r| !reads_linked(&r.expr)) {
            push_rule(&mut s, r, &scope)?;
        }
        s.push_str("        violations\n    }\n");
    }

    // Rules that read other objects (step 28d): checked once the handler
    // has loaded them, here and when one of them changes.
    let links = rule_links(view, c)?;
    if !links.is_empty() {
        s.push_str(
            "\n    /// The rules that read other objects and do not hold for this object.\n",
        );
        let mut params = vec!["&self".to_string()];
        params.extend(links.iter().map(Link::param));
        s.push_str(&layout::signature(
            4,
            "pub fn linked_violations",
            &params,
            " -> Vec<Violation>",
        ));
        s.push_str("        let mut violations = Vec::new();\n");
        let scope = ClassScope {
            links: &links,
            view,
            class: c,
            params: &[],
        };
        for r in c.rules.iter().filter(|r| reads_linked(&r.expr)) {
            push_rule(&mut s, r, &scope)?;
        }
        s.push_str("        violations\n    }\n");
    }

    // events
    if let Some((m, en)) = &c.machine {
        let state = c.state_field().map(|f| f.ident.clone()).unwrap_or_default();
        for e in &c.events {
            s.push_str(&gen_event(view, c, m, en, &state, e)?);
        }
    }
    s.push_str("}\n");
    Ok(s)
}

pub(super) fn gen_event(
    view: &View<'_>,
    c: &ClassView<'_>,
    m: &StateMachine,
    en: &str,
    state: &str,
    e: &Event<'_>,
) -> Result<String, CartridgeError> {
    let state_name = |id: &str| {
        m.states
            .iter()
            .find(|st| st.id == id)
            .map(|st| rust::pascal(&st.name))
            .unwrap_or_default()
    };
    let mut params = vec!["&mut self".to_string()];
    for p in e.params {
        let (ty, _) = prim_type(view.model, &p.r#type)
            .ok_or_else(|| unsupported(&m.id, format!("parameter {} has a class type", p.name)))?;
        let used = crate::formats::checked(p)
            || e.transitions.iter().any(|t| {
                t.guard.as_ref().is_some_and(|g| uses_param(g, &p.name))
                    || t.effect.iter().any(|a| uses_param(&a.value, &p.name))
                    || t.updates
                        .iter()
                        .any(|u| u.value.as_ref().is_some_and(|v| uses_param(v, &p.name)))
            });
        let name = rust::ident(&rust::snake(&p.name));
        params.push(if used {
            format!("{name}: {ty}")
        } else {
            format!("_{name}: {ty}")
        });
    }
    // The objects reached through associations, loaded by the handler.
    let links = event_links(view, c, e)?;
    for l in &links {
        params.push(l.param());
    }
    let mut s = format!("\n    /// The event `{}`.\n", e.name);
    s.push_str(&layout::signature(
        4,
        &format!("pub fn {}", e.method),
        &params,
        " -> Result<(), Refusal>",
    ));
    // Parameters outside their ranges are refused before anything else.
    for p in e.params {
        let Some(r) = &p.range else { continue };
        let name = rust::ident(&rust::snake(&p.name));
        s.push_str(&rust_layout::if_head(
            8,
            &outside(r, &p.r#type, &format!("&{name}"), &name),
        ));
        let call = layout::list(
            12,
            "return refuse(",
            &[
                rust::string(&e.transitions[0].id),
                rust::string(&range_message(&p.name, r)),
            ],
            ");",
            CALL,
        );
        s.push_str(&format!("            {call}\n        }}\n"));
    }
    // Texts longer than their length, shorter than their minimum or not
    // written as their format are refused too.
    for p in e.params {
        let name = rust::ident(&rust::snake(&p.name));
        let mut checks = Vec::new();
        if let Some(n) = p.length {
            checks.push((
                format!("{name}.chars().count() > {n}"),
                format!(
                    "the {} must have at most {n} characters",
                    tuml_words(&p.name)
                ),
            ));
        }
        checks.extend(crate::formats::text_checks(
            &format!("{name}.as_str()"),
            p.minimum_length,
            p.format.as_deref(),
            &tuml_words(&p.name),
        ));
        for (cond, message) in checks {
            s.push_str(&format!("        if {cond} {{\n"));
            let call = layout::list(
                12,
                "return refuse(",
                &[rust::string(&e.transitions[0].id), rust::string(&message)],
                ");",
                CALL,
            );
            s.push_str(&format!("            {call}\n        }}\n"));
        }
    }
    s.push_str(&format!("        match self.{state} {{\n"));
    let scope = ClassScope {
        links: &links,
        view,
        class: c,
        params: e.params,
    };
    // Sources whose transitions are all guarded: when no guard holds, the
    // event is refused with the conditions it needs.
    let mut guarded_only: Vec<(String, Vec<&Transition>)> = Vec::new();
    let mut handled = BTreeSet::new();
    for t in &e.transitions {
        if let Some(call) = t.calls.first() {
            return Err(unsupported(
                &t.id,
                format!(
                    "the operation {} is a bridge: services do not bind operations to libraries yet (embedded C and no_std Rust do)",
                    tuml_words(&call.operation)
                ),
            ));
        }
        let source = state_name(&t.source);
        let arm = match &t.guard {
            Some(g) => {
                let (cond, _) = rust::expr(&t.id, g, &scope)?;
                format!("{en}::{source} if {cond} => {{")
            }
            None => format!("{en}::{source} => {{"),
        };
        if 12 + arm.len() > layout::WIDTH {
            return Err(unsupported(
                &t.id,
                "the condition is too long for the generated layout; split it into a rule",
            ));
        }
        s.push_str(&format!("            {arm}\n"));
        // Effects see the values from before the event.
        let mut assigns: Vec<Effect> = Vec::new();
        for a in &t.effect {
            let f = c
                .fields
                .iter()
                .find(|f| f.attr.is_some_and(|x| x.id == a.target))
                .ok_or_else(|| unsupported(&t.id, format!("{} is not stored", a.target)))?;
            let attr = f.attr.unwrap();
            let (_, target_ty) = prim_type(view.model, &attr.r#type)
                .ok_or_else(|| unsupported(&t.id, "only values can be assigned"))?;
            let (mut value, ty) = rust::expr_doc(&t.id, &a.value, &scope)?;
            // `x = x + y` is `x += y`, as clippy asks (`assign_op_pattern`).
            if let Expr::Binary { op, lhs, rhs } = &a.value
                && matches!(lhs.as_ref(), Expr::AttrRef { attr } if *attr == a.target)
                && let Some(sym) = match op {
                    qed_model::ir::BinaryOp::Add => Some("+="),
                    qed_model::ir::BinaryOp::Sub => Some("-="),
                    qed_model::ir::BinaryOp::Mul => Some("*="),
                    _ => None,
                }
                && !f.column.nullable
                && target_ty == ty
                && matches!(ty, Ty::Int | Ty::Decimal)
            {
                let (r, rt) = rust::expr_doc(&t.id, rhs, &scope)?;
                if rt == ty {
                    assigns.push(Effect::Assign(format!("self.{} {sym}", f.ident), r));
                    continue;
                }
            }
            if target_ty == Ty::Decimal && ty == Ty::Int {
                value = Doc::call("Decimal::from", vec![value]);
            }
            if ty == Ty::Text {
                value = match &a.value {
                    Expr::StringLit { .. } => value.method("to_string", vec![]),
                    _ => value.method("clone", vec![]),
                };
            }
            if f.column.nullable {
                value = Doc::call("Some", vec![value]);
            }
            assigns.push(Effect::Assign(format!("self.{} =", f.ident), value));
        }
        for u in &t.updates {
            let f = c
                .fields
                .iter()
                .find(|f| {
                    f.attr.is_some_and(|x| x.id == u.target) && f.column.max_elements.is_some()
                })
                .ok_or_else(|| unsupported(&t.id, format!("{} is not a stored list", u.target)))?;
            let Some(x) = &u.value else {
                assigns.push(Effect::Clear(f.ident.clone()));
                continue;
            };
            let (_, target_ty) = prim_type(view.model, &f.attr.unwrap().r#type)
                .ok_or_else(|| unsupported(&t.id, "only values can be added to a list"))?;
            let (mut value, ty) = rust::expr_doc(&t.id, x, &scope)?;
            if target_ty == Ty::Decimal && ty == Ty::Int {
                value = Doc::call("Decimal::from", vec![value]);
            }
            if ty == Ty::Text {
                value = match x {
                    Expr::StringLit { .. } => value.method("to_string", vec![]),
                    _ => value.method("clone", vec![]),
                };
            }
            assigns.push(Effect::Push(f.ident.clone(), value));
        }
        // Effects read the values from before the event: with more than one,
        // every value is computed first.
        let push = |field: &str, value: Doc| {
            Doc::atom(format!("self.{field}")).method("push", vec![value])
        };
        if assigns.len() == 1 {
            match assigns.pop() {
                Some(Effect::Assign(head, value)) => {
                    s.push_str(&rust_layout::statement(16, &head, &value, ";"));
                }
                Some(Effect::Push(field, value)) => {
                    s.push_str(&rust_layout::statement(16, "", &push(&field, value), ";"));
                }
                Some(Effect::Clear(field)) => {
                    s.push_str(&format!("                self.{field}.clear();\n"));
                }
                None => {}
            }
        } else {
            for (i, a) in assigns.iter().enumerate() {
                if let Effect::Assign(_, value) | Effect::Push(_, value) = a {
                    s.push_str(&rust_layout::statement(
                        16,
                        &format!("let value_{i} ="),
                        value,
                        ";",
                    ));
                }
            }
            for (i, a) in assigns.into_iter().enumerate() {
                let line = match a {
                    Effect::Assign(head, _) => format!("{head} value_{i};"),
                    Effect::Push(field, _) => format!("self.{field}.push(value_{i});"),
                    Effect::Clear(field) => format!("self.{field}.clear();"),
                };
                s.push_str(&format!("                {line}\n"));
            }
        }
        s.push_str(&format!(
            "                self.{state} = {en}::{};\n                Ok(())\n            }}\n",
            state_name(&t.target)
        ));
        if t.guard.is_some() {
            match guarded_only.iter_mut().find(|(src, _)| *src == source) {
                Some((_, ts)) => ts.push(t),
                None => guarded_only.push((source.clone(), vec![t])),
            }
        } else {
            handled.insert(source.clone());
        }
    }
    for (source, ts) in &guarded_only {
        if handled.contains(source) {
            continue;
        }
        let mut conditions = Vec::new();
        for t in ts {
            if let Some(text) =
                qed_model::tuml::guard_condition(t).map_err(|x| unsupported(&t.id, x.message))?
            {
                conditions.push(text);
            }
        }
        let message = format!(
            "{} needs this condition, which does not hold: {}",
            e.name,
            conditions.join(" or ")
        );
        s.push_str(&layout::arm(
            12,
            &format!("{en}::{source}"),
            "refuse",
            &[rust::string(&ts[0].id), rust::string(&message)],
        ));
        handled.insert(source.clone());
    }
    if m.states.len() > handled.len() {
        s.push_str(&layout::arm(
            12,
            "state",
            "not_allowed",
            &[
                rust::string(&m.id),
                rust::string(&e.name),
                "state.as_str()".to_string(),
            ],
        ));
    }
    s.push_str("        }\n    }\n");
    Ok(s)
}

/// One effect of a transition.
enum Effect {
    /// `self.x = value;` (or `+=`, `-=`, `*=`): the head and the value.
    Assign(String, Doc),
    /// `self.list.push(value);`
    Push(String, Doc),
    /// `self.list.clear();`
    Clear(String),
}

/// One rule of `violations`: `let holds = …; if !holds { … }`.
fn push_rule(
    s: &mut String,
    r: &Invariant,
    scope: &ClassScope<'_, '_>,
) -> Result<(), CartridgeError> {
    let (cond, _) = rust::expr_doc(&r.id, &r.expr, scope)?;
    let text = qed_model::tuml::rule_condition(r).map_err(|e| unsupported(&r.id, e.message))?;
    let message = format!("rule \"{}\": {}", tuml_words(&r.name), text);
    s.push_str(&rust_layout::statement(8, "let holds =", &cond, ";"));
    s.push_str("        if !holds {\n");
    let call = layout::list(
        12,
        "violations.push(Violation::rule(",
        &[rust::string(&r.id), rust::string(&message)],
        "));",
        // The whole `Violation::rule(..)` is the argument of `push`.
        CALL - "Violation::rule()".len(),
    );
    s.push_str(&format!("            {call}\n        }}\n"));
    Ok(())
}
