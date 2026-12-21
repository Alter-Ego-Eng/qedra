//! The source file's functions: rules, initialisation, postconditions and events.

use super::syntax::*;
use super::*;

impl<'a> Gen<'a> {
    pub(super) fn rules_hold(&self, c: &ClassGen<'_>) -> Result<Vec<TopLevel>, CartridgeError> {
        // The predicate's conjuncts, in ACSL, as the checks are written.
        let mut acc: Vec<C> = Vec::new();
        let mut left_out: Vec<String> = Vec::new();
        let holds_and = |x: C| set("holds", binary(BinaryOperator::And, atom("holds"), x));
        let mut checked = vec![set("holds", atom("true"))];
        for f in &c.fields {
            if let Some((n, _)) = f.capacity {
                checked.push(comment_line(format!("{}: at most {n} values", f.attr.id)));
                checked.push(holds_and(paren(binary(
                    BinaryOperator::LessOrEqual,
                    atom(format!("self->{}", f.count())),
                    atom(format!("{n}U")),
                ))));
                acc.push(le(atom(format!("self->{}", f.count())), num(n)));
            }
            let Some(r) = &f.range else { continue };
            let (_, lo, hi) = storage(r);
            // The checks of a value, or of the element at `at` of a list.
            let bounds = |at: &str| {
                let element = match f.capacity {
                    Some(_) => format!("self->{}[{at}]", f.ident),
                    None => format!("self->{}", f.ident),
                };
                let bound = |operator, v: i64| {
                    paren(binary(
                        operator,
                        int32(atom(element.clone())),
                        atom(int_lit(v).0),
                    ))
                };
                let mut checks = Vec::new();
                if r.min > lo {
                    checks.push(bound(BinaryOperator::GreaterOrEqual, r.min));
                }
                if r.max < hi {
                    checks.push(bound(BinaryOperator::LessOrEqual, r.max));
                }
                checks
            };
            let checks = bounds("position");
            if checks.is_empty() {
                continue;
            }
            if let Some((n, count_type)) = f.capacity {
                let each = || bounds("i").into_iter().reduce(both).expect("a check");
                // In parentheses: a quantifier reaches as far right as it can.
                let all = paren(forall(implies(
                    lt(le(num(0), atom("i")), atom(format!("self->{}", f.count()))),
                    paren(each()),
                )));
                let before = acc
                    .iter()
                    .cloned()
                    .reduce(both)
                    .unwrap_or_else(|| atom("\\true"));
                checked.push(comment_line(format!(
                    "{}: each from {} to {}",
                    f.attr.id,
                    words_num(r.min),
                    words_num(r.max)
                )));
                let (first, last) = position_bounds("position", n);
                checked.push(counted(
                    vec![
                        first,
                        invariant(iff(
                            atom("holds"),
                            paren(both(
                                before,
                                paren(forall(implies(
                                    lt(le(num(0), atom("i")), atom("position")),
                                    paren(each()),
                                ))),
                            )),
                        )),
                        invariant(le(atom("position"), atom(format!("self->{}", f.count())))),
                        loop_assigns(vec![atom("position"), atom("holds")]),
                        last,
                    ],
                    count_type,
                    within(&f.count(), n),
                    checks.into_iter().map(holds_and).collect(),
                ));
                acc.push(all);
                continue;
            }
            checked.push(comment_line(format!(
                "{}: from {} to {}",
                f.attr.id,
                words_num(r.min),
                words_num(r.max)
            )));
            for check in checks {
                acc.push(check.clone());
                checked.push(holds_and(check));
            }
        }
        for inv in &c.class.invariants {
            let v = rewrite::value(self.model, targets::c(), &lower(&inv.expr));
            let (x, ty, _) = self.cexpr(c, &[], &inv.id, &v, "self->")?;
            if ty != CTy::Bool {
                return Err(unsupported(&inv.id, "a rule is a true/false condition"));
            }
            let calls = calls_function(&print_c(&x)?);
            let conjunct = paren(x.clone());
            checked.push(comment_line(format!(
                "{}: rule \"{}\"",
                inv.id,
                tuml_words(&inv.name)
            )));
            checked.push(holds_and(paren(x)));
            if calls {
                left_out.push(inv.id.clone());
            } else {
                acc.push(conjunct);
            }
        }
        self.complete.set(left_out.is_empty());
        let name = format!("{}_valid", c.prefix);
        let mut notes = Vec::new();
        if !left_out.is_empty() {
            notes.push(format!(
                "ACSL: {name} leaves out {}, which call a function; {}_rules_hold checks them.",
                left_out.join(", "),
                c.prefix
            ));
        }
        // One conjunct a line, under the first: the predicate's layout.
        let body = if acc.is_empty() {
            "\\true".to_string()
        } else {
            let mut lines = Vec::new();
            for x in &acc {
                lines.push(print_c(x)?);
            }
            lines.join("\n      && ")
        };
        let predicate = TopLevel::Predicate {
            notes,
            name: name.clone(),
            parameter: format!("{}_t *self", c.prefix),
            body: format!("      {body}"),
        };
        let valid = || {
            paren(both(
                ne(atom("self"), atom("\\null")),
                call(name.clone(), vec![atom("self")]),
            ))
        };
        let mut contract = vec![
            requires(either(
                eq(atom("self"), atom("\\null")),
                builtin("\\valid_read", vec![atom("self")]),
            )),
            assigns_nothing(),
            ensures(implies(atom("\\result"), valid())),
        ];
        if self.complete.get() {
            contract.push(ensures(implies(valid(), atom("\\result"))));
        }
        let function = Function {
            documentation: None,
            comment: None,
            contract: Some(Annotation { clauses: contract }),
            r#static: false,
            return_type: "bool".into(),
            name: format!("{}_rules_hold", c.prefix),
            parameters: vec![format!("const {}_t *self", c.prefix)],
            body: vec![
                declare(false, "bool", "holds", atom("false")),
                if_then(
                    binary(BinaryOperator::NotEqual, atom("self"), atom("NULL")),
                    checked,
                    Vec::new(),
                ),
                ret("holds"),
            ],
        };
        Ok(vec![predicate, definition(function)])
    }

    pub(super) fn init(&self, c: &ClassGen<'_>) -> Result<TopLevel, CartridgeError> {
        let status = |o| atom(self.status(o));
        let null = || atom("\\null");
        let result = || atom("\\result");
        let mut contract = vec![
            requires(either(
                eq(atom("self"), null()),
                builtin("\\valid", vec![atom("self")]),
            )),
            assigns(vec![atom("*self")]),
            ensures(implies(
                eq(atom("self"), null()),
                eq(result(), status(Outcome::InvalidArgument)),
            )),
            ensures(implies(
                eq(result(), status(Outcome::Ok)),
                call(format!("{}_valid", c.prefix), vec![atom("self")]),
            )),
        ];
        if self.complete.get() {
            contract.push(ensures(implies(
                ne(atom("self"), null()),
                eq(result(), status(Outcome::Ok)),
            )));
        }
        let mut set_up = Vec::new();
        for f in &c.fields {
            if let Some((n, count_type)) = f.capacity {
                // A list starts empty; its elements hold a value of the type.
                let fill = match &f.ty {
                    CTy::Int => literal(f, 0),
                    CTy::Bool => "false".to_string(),
                    CTy::Enum(e) => self
                        .model
                        .enums
                        .iter()
                        .find(|x| x.id == *e)
                        .and_then(|x| x.literals.first())
                        .and_then(|l| self.enum_literal(&l.id))
                        .ok_or_else(|| unsupported(&f.attr.id, "an enumeration without values"))?,
                };
                let (first, last) = position_bounds("position", n);
                set_up.push(counted(
                    vec![
                        first,
                        loop_assigns(vec![
                            atom("position"),
                            C::Index {
                                array: Box::new(atom(format!("self->{}", f.ident))),
                                position: Box::new(range(num(0), minus(num(n), num(1)))),
                            },
                        ]),
                        last,
                    ],
                    count_type,
                    binary(
                        BinaryOperator::Less,
                        atom("position"),
                        atom(format!("{n}U")),
                    ),
                    vec![set(format!("self->{}[position]", f.ident), atom(fill))],
                ));
                set_up.push(set(format!("self->{}", f.count()), atom("0U")));
                continue;
            }
            let e = f.attr.initial.as_ref().unwrap();
            let value = match (e, &f.ty) {
                (Expr::IntLit { value }, CTy::Int) => literal(f, *value),
                (Expr::BoolLit { value }, CTy::Bool) => value.to_string(),
                (Expr::EnumLit { literal }, CTy::Enum(_)) => {
                    self.enum_literal(literal).ok_or_else(|| {
                        unsupported(&f.attr.id, "the initial value is not a known literal")
                    })?
                }
                _ => {
                    return Err(unsupported(
                        &f.attr.id,
                        "the initial value does not match the type",
                    ));
                }
            };
            set_up.push(set(format!("self->{}", f.ident), atom(value)));
        }
        if let Some(m) = c.machine {
            set_up.push(set(
                format!("self->{}", c.state_field),
                atom(c.state_literal(&m.initial)),
            ));
        }
        set_up.push(if_then(
            not(call(format!("{}_rules_hold", c.prefix), vec![atom("self")])),
            vec![set("status", status(Outcome::RuleBroken))],
            vec![otherwise(vec![comment_line(
                "The initial values keep the rules.",
            )])],
        ));
        let function = Function {
            documentation: None,
            comment: None,
            contract: Some(Annotation { clauses: contract }),
            r#static: false,
            return_type: self.status_type(),
            name: format!("{}_init", c.prefix),
            parameters: vec![format!("{}_t *self", c.prefix)],
            body: vec![
                declare(false, &self.status_type(), "status", status(Outcome::Ok)),
                if_then(
                    binary(BinaryOperator::Equal, atom("self"), atom("NULL")),
                    vec![set("status", status(Outcome::InvalidArgument))],
                    vec![otherwise(set_up)],
                ),
                ret("status"),
            ],
        };
        Ok(definition(function))
    }

    /// The postconditions (`afterwards …`) of an event's transitions, as
    /// `ensures` clauses: when the event succeeds from the transition's
    /// source, with its condition true and no earlier branch's, the
    /// postcondition holds, reading `\old` values before the event. The gate
    /// proved them from the model; Frama-C proves them of this code.
    /// Conditions on lists call helper functions, which ACSL cannot: those
    /// postconditions are left to the derived tests, and said so in a C
    /// comment before the contract (returned second; MISRA C rule 3.1
    /// forbids `//` inside the contract's block comment).
    pub(super) fn postconditions(
        &self,
        c: &ClassGen<'_>,
        e: &EventView<'_>,
        p: &Procedure,
    ) -> Result<(Vec<Clause>, Vec<String>), CartridgeError> {
        let mut out = Vec::new();
        let mut notes = Vec::new();
        let old = |x: C| C::Old { inner: Box::new(x) };
        for (k, b) in p.branches.iter().enumerate() {
            let Some(post) = &b.afterwards else { continue };
            let id = &b.transition;
            let reads_lists = |x: &Value| procedure::reads_lists(x);
            let earlier: Vec<&procedure::Branch> = p.branches[..k]
                .iter()
                .filter(|o| o.source == b.source)
                .collect();
            if reads_lists(post)
                || b.condition.as_ref().is_some_and(reads_lists)
                || earlier
                    .iter()
                    .any(|o| o.condition.as_ref().is_some_and(reads_lists))
            {
                notes.push(format!(
                    "{id}: its postcondition reads a list; the derived tests check it."
                ));
                continue;
            }
            let mut cond = vec![
                ne(atom("self"), atom("\\null")),
                eq(atom("\\result"), atom(self.status(Outcome::Ok))),
                old(eq(
                    atom(format!("self->{}", c.state_field)),
                    atom(c.state_literal(&b.source)),
                )),
            ];
            if let Some(g) = &b.condition {
                cond.push(old(self.cexpr(c, e.params, id, g, "self->")?.0));
            }
            for o in earlier {
                if let Some(g) = &o.condition {
                    cond.push(not(old(self.cexpr(c, e.params, id, g, "self->")?.0)));
                }
            }
            let cond = cond.into_iter().reduce(both).expect("three conditions");
            out.push(ensures(implies(
                paren(cond),
                paren(self.cexpr(c, e.params, id, post, "self->")?.0),
            )));
        }
        Ok((out, notes))
    }

    pub(super) fn event(
        &self,
        c: &ClassGen<'_>,
        e: &EventView<'_>,
        p: &Procedure,
    ) -> Result<TopLevel, CartridgeError> {
        let status = |o| atom(self.status(o));
        let (posts, notes) = self.postconditions(c, e, p)?;
        let null = || atom("\\null");
        let result = || atom("\\result");
        let valid = || call(format!("{}_valid", c.prefix), vec![atom("self")]);
        // Every field as it was, a term a line.
        let same = unchanged(c)
            .into_iter()
            .reduce(|a, b| C::Continued {
                left: Box::new(a),
                right: Box::new(b),
            })
            .expect("the state at least");
        let mut contract = vec![
            requires(either(
                eq(atom("self"), null()),
                paren(both(builtin("\\valid", vec![atom("self")]), valid())),
            )),
            assigns(vec![atom("*self")]),
            ensures(implies(
                eq(atom("self"), null()),
                eq(result(), status(Outcome::InvalidArgument)),
            )),
            ensures(implies(ne(atom("self"), null()), valid())),
            ensures(implies(
                paren(both(
                    ne(atom("self"), null()),
                    ne(result(), status(Outcome::Ok)),
                )),
                paren(same),
            )),
        ];
        if self.complete.get() {
            contract.push(ensures(ne(result(), status(Outcome::RuleBroken))));
        }
        contract.extend(posts);
        let mut body = vec![declare(
            false,
            &self.status_type(),
            "status",
            status(Outcome::NotAllowed),
        )];
        // Parameters that no condition or effect reads.
        for (param, a) in e.params.iter().zip(&p.arguments) {
            if !a.read {
                body.push(expression(C::Cast {
                    type_name: "void".into(),
                    operand: Box::new(atom(self.param_ident(param))),
                }));
            }
        }
        let mut range_checks = Vec::new();
        for (param, a) in e.params.iter().zip(&p.arguments) {
            let Some(r) = &a.range else { continue };
            let name = self.param_ident(param);
            if r.min > INT32_MIN {
                range_checks.push(paren(binary(
                    BinaryOperator::Less,
                    atom(name.clone()),
                    atom(int_lit(r.min).0),
                )));
            }
            if r.max < INT32_MAX {
                range_checks.push(paren(binary(
                    BinaryOperator::Greater,
                    atom(name),
                    atom(int_lit(r.max).0),
                )));
            }
        }
        let mut checks = Vec::new();
        if let Some(out_of_range) = any_of(range_checks) {
            checks.push(else_if(
                out_of_range,
                vec![set("status", status(Outcome::OutOfRange))],
            ));
        }
        let m = c.machine.unwrap();
        // With arrays, assigned rather than initialised: cppcheck takes the
        // initialiser for a partial array initialisation (rule 9.3).
        let object = format!("{}_t", c.prefix);
        let mut step = if c.fields.iter().any(|f| f.capacity.is_some()) {
            vec![declare_only(&object, "next"), set("next", atom("*self"))]
        } else {
            vec![declare(false, &object, "next", atom("*self"))]
        };
        // The transitions and the refusals, in order, as `if` and `else if`.
        let mut branches: Vec<(C, Vec<Statement>)> = Vec::new();
        for b in &p.branches {
            let id = &b.transition;
            let in_source = paren(binary(
                BinaryOperator::Equal,
                atom(format!("self->{}", c.state_field)),
                atom(c.state_literal(&b.source)),
            ));
            let cond = match (&b.condition, b.guarded) {
                (Some(g), true) => {
                    let (x, ty, _) = self.cexpr(c, e.params, id, g, "self->")?;
                    if ty != CTy::Bool {
                        return Err(unsupported(id, "a condition is true or false"));
                    }
                    let joined = binary(BinaryOperator::And, in_source.clone(), paren(x.clone()));
                    let open = if branches.is_empty() {
                        "        if ("
                    } else {
                        "        } else if ("
                    };
                    if open.len() + print_c(&joined)?.len() + 3 <= WIDTH {
                        joined
                    } else {
                        // The condition of the transition on its own line.
                        C::Continued {
                            left: Box::new(in_source),
                            right: Box::new(paren(x)),
                        }
                    }
                }
                _ => in_source,
            };
            let mut then = vec![comment_line(id.clone())];
            for a in &b.writes {
                let f = c
                    .fields
                    .iter()
                    .find(|f| f.attr.id == a.attribute)
                    .ok_or_else(|| unsupported(id, format!("{} is not stored", a.attribute)))?;
                let x = self.cexpr(c, e.params, id, &a.value, "self->")?;
                if x.1 != f.ty {
                    return Err(unsupported(
                        id,
                        "the value does not have the attribute's type",
                    ));
                }
                let value = stored(f, &a.value, x, &mut then);
                then.push(set(format!("next.{}", f.ident), value));
            }
            then.push(set(
                format!("next.{}", c.state_field),
                atom(c.state_literal(&b.target)),
            ));
            then.push(set("status", status(Outcome::Ok)));
            for u in &b.updates {
                let f = c
                    .fields
                    .iter()
                    .find(|f| f.attr.id == u.list && f.capacity.is_some())
                    .ok_or_else(|| unsupported(id, format!("{} is not a list", u.list)))?;
                let (n, _) = f.capacity.unwrap();
                let Some(x) = &u.value else {
                    then.push(set(format!("next.{}", f.count()), atom("0U")));
                    continue;
                };
                // The gate proved there is room (rule R.ListFull); the check
                // keeps every write inside the array regardless.
                let v = self.cexpr(c, e.params, id, x, "self->")?;
                if v.1 != f.ty {
                    return Err(unsupported(
                        id,
                        "the value does not have the type of the list's elements",
                    ));
                }
                let mut add = Vec::new();
                let value = stored(f, x, v, &mut add);
                add.push(set(format!("next.{}[next.{}]", f.ident, f.count()), value));
                add.push(expression(increment(&format!("next.{}", f.count()))));
                then.push(if_then(
                    binary(
                        BinaryOperator::Less,
                        atom(format!("next.{}", f.count())),
                        atom(format!("{n}U")),
                    ),
                    add,
                    vec![otherwise(vec![
                        comment_line("Unreachable: the gate proved there is room."),
                        set("status", status(Outcome::RuleBroken)),
                    ])],
                ));
            }
            for call in &b.calls {
                then.extend(self.call(c, e, id, call)?);
            }
            branches.push((cond, then));
        }
        for source in &p.refused {
            branches.push((
                binary(
                    BinaryOperator::Equal,
                    atom(format!("self->{}", c.state_field)),
                    atom(c.state_literal(source)),
                ),
                vec![
                    comment_line(format!(
                        "{} in {}: no condition holds",
                        tuml_words(&e.name),
                        c.state_name(source)
                    )),
                    set("status", status(Outcome::Refused)),
                ],
            ));
        }
        let mut branches = branches.into_iter();
        let (first, then) = branches
            .next()
            .ok_or_else(|| unsupported(&e.name, "an event that no transition takes"))?;
        let mut alternatives: Vec<Statement> =
            branches.map(|(cond, then)| else_if(cond, then)).collect();
        alternatives.push(otherwise(vec![
            comment_line(format!(
                "{}: {} is not allowed in this state",
                m.id,
                tuml_words(&e.name)
            )),
            set("status", status(Outcome::NotAllowed)),
        ]));
        step.push(if_then(first, then, alternatives));
        step.push(if_then(
            binary(BinaryOperator::Equal, atom("status"), status(Outcome::Ok)),
            vec![if_then(
                call(format!("{}_rules_hold", c.prefix), vec![atom("&next")]),
                vec![set("*self", atom("next"))],
                vec![otherwise(vec![set("status", status(Outcome::RuleBroken))])],
            )],
            vec![otherwise(vec![comment_line("The object is unchanged.")])],
        ));
        checks.push(otherwise(step));
        body.push(if_then(
            binary(BinaryOperator::Equal, atom("self"), atom("NULL")),
            vec![set("status", status(Outcome::InvalidArgument))],
            checks,
        ));
        body.push(ret("status"));
        let function = Function {
            documentation: None,
            comment: None,
            contract: Some(Annotation { clauses: contract }),
            r#static: false,
            return_type: self.status_type(),
            name: e.function.clone(),
            parameters: self.event_parameters(c, e),
            body,
        };
        Ok(TopLevel::Definition { notes, function })
    }
}

/// The value stored in a field or a list's element: a constant as a
/// literal of the field's type; a calculation named first (MISRA C:2012
/// rule 10.8: a calculation is not cast to another type directly; the gate
/// proved the value fits the attribute's range), then cast.
fn stored(
    f: &Field<'_>,
    v: &Value,
    (x, ty, atomic): (C, CTy, bool),
    before: &mut Vec<Statement>,
) -> C {
    if let Value::Constant { value } = v {
        atom(literal(f, *value))
    } else if ty == CTy::Int && !atomic {
        let local = format!("{}_value", f.ident);
        before.push(declare(true, "int32_t", &local, x));
        C::Cast {
            type_name: f.c_type.clone(),
            operand: Box::new(atom(local)),
        }
    } else if ty == CTy::Int {
        C::Cast {
            type_name: f.c_type.clone(),
            operand: Box::new(x),
        }
    } else {
        x
    }
}
