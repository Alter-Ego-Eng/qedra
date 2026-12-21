//! The header: types, bridges, classes, queries and event signatures, with ACSL contracts.

use super::syntax::*;
use super::*;

impl<'a> Gen<'a> {
    pub(super) fn header(&self) -> Result<String, CartridgeError> {
        let mut items = Vec::new();
        if let Some(d) = &self.model.description {
            items.push(TopLevel::DocumentationBlock { text: d.clone() });
        }
        // Status codes
        items.push(TopLevel::EnumType {
            documentation: None,
            summary: Some("The result of an operation.".into()),
            members: targets::c()
                .statuses
                .iter()
                .map(|st| EnumMember {
                    name: format!("{}_{}", self.prefix.to_ascii_uppercase(), st.name),
                    note: Some(st.description.clone()),
                })
                .collect(),
            name: self.status_type(),
        });
        // Enumerations
        for e in &self.model.enums {
            items.push(TopLevel::EnumType {
                documentation: Some(format!(
                    "{}\n\nModel element `{}`.",
                    e.description.as_deref().unwrap_or(&e.name),
                    e.id
                )),
                summary: None,
                members: e
                    .literals
                    .iter()
                    .map(|l| EnumMember {
                        name: self.enum_literal(&l.id).unwrap_or_default(),
                        note: None,
                    })
                    .collect(),
                name: self.enum_type(&e.id),
            });
        }
        // Library operations are generated in the source; bridges are
        // declared for the integrator.
        for b in self.bridges.iter().filter(|b| b.op.cases.is_empty()) {
            items.push(self.bridge_header(b));
        }
        for c in &self.classes {
            items.extend(self.class_header(c)?);
        }
        print_file(&File {
            banner: self.banner(),
            guard: Some(format!("{}_H", self.prefix.to_ascii_uppercase())),
            includes: vec!["<stdbool.h>".into(), "<stdint.h>".into()],
            items,
        })
    }

    /// `probe_median`: the function of an operation, which the integrator
    /// implements with a library.
    pub(super) fn bridge_function(&self, b: &bounded::Bridge<'_>) -> String {
        format!("{}_{}", self.prefix, c_ident(&snake(&b.op.name)))
    }

    pub(super) fn bridge_c_type(&self, k: &Kind) -> String {
        match k {
            Kind::IntKind { .. } => "int32_t".to_string(),
            Kind::BoolKind => "bool".to_string(),
            Kind::EnumKind { enumeration } => self.enum_type(enumeration),
        }
    }

    pub(super) fn bridge_params(&self, b: &bounded::Bridge<'_>) -> Vec<String> {
        let mut params = Vec::new();
        for (p, k) in b.op.params.iter().zip(&b.kinds) {
            let name = c_ident(&snake(&p.name));
            let ty = self.bridge_c_type(k);
            if p.capacity.is_some() {
                params.push(format!("const {ty} {name}[]"));
                params.push(format!("uint32_t {name}_count"));
            } else {
                params.push(format!("{ty} {name}"));
            }
        }
        if b.op.refuses {
            params.push(format!("{} *result", self.bridge_c_type(&b.result)));
        }
        params
    }

    /// The clauses of [`Gen::bridge_acsl`], without their semicolons.
    pub(super) fn bridge_clauses(&self, b: &bounded::Bridge<'_>, proved: bool) -> Vec<Clause> {
        let mut lines = Vec::new();
        for p in &b.op.params {
            let name = c_ident(&snake(&p.name));
            match (p.capacity, &p.range) {
                (Some(n), _) => lines.push(requires(builtin(
                    "\\valid_read",
                    vec![plus(
                        atom(name),
                        paren(range(num(0), minus(num(n), num(1)))),
                    )],
                ))),
                (None, Some(r)) if matches!(p.r#type, TypeRef::PrimTypeRef { .. }) => {
                    lines.push(requires(between(
                        atom(int_lit(r.min).0),
                        atom(name),
                        atom(int_lit(r.max).0),
                    )))
                }
                _ => {}
            }
        }
        let range = match (&b.result, &b.op.result.range) {
            (Kind::IntKind { .. }, Some(r)) => Some((int_lit(r.min).0, int_lit(r.max).0)),
            _ => None,
        };
        if b.op.refuses {
            lines.push(requires(builtin("\\valid", vec![atom("result")])));
            lines.push(assigns(vec![atom("*result")]));
            if let (true, Some((lo, hi))) = (proved, &range) {
                lines.push(ensures(implies(
                    atom("\\result"),
                    between(atom(lo), atom("*result"), atom(hi)),
                )));
            }
        } else {
            lines.push(assigns_nothing());
            if let (true, Some((lo, hi))) = (proved, &range) {
                lines.push(ensures(between(atom(lo), atom("\\result"), atom(hi))));
            }
        }
        lines
    }

    /// The declaration of an operation's function, with its contract.
    pub(super) fn bridge_header(&self, b: &bounded::Bridge<'_>) -> TopLevel {
        let mut text =
            b.op.description
                .clone()
                .unwrap_or_else(|| format!("The operation `{}`.", tuml_words(&b.op.name)));
        text.push_str(&format!(
            "\n\nModel element `{}`. Provided by the integrator, with a library of the\ntarget; the generated code checks its result against the contract.",
            b.op.id
        ));
        let bounds = |r: &Option<qed_model::ir::Range>| match r {
            Some(r) => format!(" from {} to {}", words_num(r.min), words_num(r.max)),
            None => String::new(),
        };
        let mut lines = Vec::new();
        for p in &b.op.params {
            let name = c_ident(&snake(&p.name));
            if let Some(n) = p.capacity {
                let each = match &p.range {
                    Some(_) => format!(", each{}", bounds(&p.range)),
                    None => String::new(),
                };
                lines.push(format!("@param {name} at most {n} values{each}"));
                lines.push(format!("@param {name}_count how many values {name} holds"));
            } else {
                lines.push(format!("@param {name}{}", bounds(&p.range)));
            }
        }
        if b.op.refuses {
            lines.push(format!(
                "@param result the result{}",
                bounds(&b.op.result.range)
            ));
            lines.push(
                "@return true with a result; false when it refuses (the event is then refused)"
                    .to_string(),
            );
        } else {
            lines.push(format!("@return the result{}", bounds(&b.op.result.range)));
        }
        text.push('\n');
        for l in lines {
            text.push_str(&format!("\n{l}"));
        }
        let ret = if b.op.refuses {
            "bool".to_string()
        } else {
            self.bridge_c_type(&b.result)
        };
        TopLevel::Prototype {
            documentation: Some(text),
            contract: Some(Annotation {
                clauses: self.bridge_clauses(b, false),
            }),
            return_type: ret,
            name: self.bridge_function(b),
            parameters: self.bridge_params(b),
        }
    }

    pub(super) fn class_header(&self, c: &ClassGen<'_>) -> Result<Vec<TopLevel>, CartridgeError> {
        let mut items = Vec::new();
        if let Some(m) = c.machine {
            items.push(TopLevel::EnumType {
                documentation: Some(format!(
                    "{}\n\nModel element `{}`.",
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of {} {}.", m.name, c.class.name)),
                    m.id
                )),
                summary: None,
                members: m
                    .states
                    .iter()
                    .map(|st| EnumMember {
                        name: c.state_literal(&st.id),
                        note: None,
                    })
                    .collect(),
                name: c.state_type.clone(),
            });
        }
        // Members by alignment, widest first, so the struct has no padding
        // between them; model order within a width. Enumerations last:
        // their size is the target's (1 byte with the short enums of the
        // Arm embedded ABI, 4 on most hosts).
        let mut members: Vec<(u8, Member)> = Vec::new();
        for f in &c.fields {
            let mut text = f.attr.description.clone().unwrap_or_default();
            let bounds = match (&f.range, f.capacity) {
                (Some(r), None) => format!("From {} to {}.", words_num(r.min), words_num(r.max)),
                (Some(r), Some((n, _))) => format!(
                    "At most {n} values, each from {} to {}: the first `{}` elements.",
                    words_num(r.min),
                    words_num(r.max),
                    f.count()
                ),
                (None, Some((n, _))) => {
                    format!("At most {n} values: the first `{}` elements.", f.count())
                }
                (None, None) => String::new(),
            };
            if !bounds.is_empty() {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&bounds);
            }
            let member = |length| Member {
                documentation: (!text.is_empty()).then(|| text.clone()),
                type_name: f.c_type.clone(),
                name: f.ident.clone(),
                length,
            };
            match f.capacity {
                Some((n, count_type)) => {
                    members.push((width_rank(&f.c_type), member(Some(n))));
                    members.push((
                        width_rank(count_type),
                        Member {
                            documentation: None,
                            type_name: count_type.into(),
                            name: f.count(),
                            length: None,
                        },
                    ));
                }
                None => members.push((width_rank(&f.c_type), member(None))),
            }
        }
        if c.machine.is_some() {
            members.push((
                3,
                Member {
                    documentation: None,
                    type_name: c.state_type.clone(),
                    name: c.state_field.clone(),
                    length: None,
                },
            ));
        }
        members.sort_by_key(|m| m.0);
        items.push(TopLevel::StructType {
            documentation: Some(format!(
                "{}\n\nModel element `{}`.",
                c.class
                    .description
                    .clone()
                    .unwrap_or_else(|| format!("A {}.", c.class.name)),
                c.class.id
            )),
            members: members.into_iter().map(|(_, m)| m).collect(),
            name: format!("{}_t", c.prefix),
        });
        let t = format!("{}_t", c.prefix);
        items.push(TopLevel::Prototype {
            documentation: Some(format!(
                "Set every value of a {} to its initial value{}.\n\n@retval {} the rules of the model hold for the initial values\n@retval {} they do not\n@retval {} `self` is NULL",
                c.class.name,
                if c.machine.is_some() {
                    ", in the initial state"
                } else {
                    ""
                },
                self.status(Outcome::Ok),
                self.status(Outcome::RuleBroken),
                self.status(Outcome::InvalidArgument),
            )),
            contract: None,
            return_type: self.status_type(),
            name: format!("{}_init", c.prefix),
            parameters: vec![format!("{t} *self")],
        });
        items.push(TopLevel::Prototype {
            documentation: Some(format!(
                "Whether the ranges and rules of the model hold for a {}.",
                c.class.name
            )),
            contract: None,
            return_type: "bool".into(),
            name: format!("{}_rules_hold", c.prefix),
            parameters: vec![format!("const {t} *self")],
        });
        for e in &c.events {
            items.push(TopLevel::Prototype {
                documentation: Some(self.event_doc(c.machine.unwrap(), e, self.procedure(c, e)?)),
                contract: None,
                return_type: self.status_type(),
                name: e.function.clone(),
                parameters: self.event_parameters(c, e),
            });
        }
        for q in self.queries.iter().filter(|q| q.class == c.class.id) {
            items.push(TopLevel::Prototype {
                documentation: Some(self.query_doc(c, q)?),
                contract: None,
                return_type: self.status_type(),
                name: self.query_function(c, q),
                parameters: self.query_parameters(c, q)?,
            });
        }
        Ok(items)
    }

    /// `pump_high_readings`.
    pub(super) fn query_function(
        &self,
        c: &ClassGen<'_>,
        bq: &bounded::BoundedQuery<'_>,
    ) -> String {
        format!("{}_{}", c.prefix, c_ident(&snake(&bq.query.name)))
    }

    pub(super) fn query_parameters(
        &self,
        c: &ClassGen<'_>,
        bq: &bounded::BoundedQuery<'_>,
    ) -> Result<Vec<String>, CartridgeError> {
        let f = list_field(c, &bq.query.id, bq.list)?;
        let (n, count_type) = f.capacity.expect("a list field");
        let mut params = vec![format!("const {}_t *self", c.prefix)];
        for p in &bq.query.params {
            params.push(format!("{} {}", self.param_c_type(p), self.param_ident(p)));
        }
        params.push(format!("{} found_values[{n}]", f.c_type));
        params.push(format!("{count_type} *found_count"));
        Ok(params)
    }

    /// A query's documentation.
    pub(super) fn query_doc(
        &self,
        c: &ClassGen<'_>,
        bq: &bounded::BoundedQuery<'_>,
    ) -> Result<String, CartridgeError> {
        let q = bq.query;
        let f = list_field(c, &q.id, bq.list)?;
        let mut s = format!(
            "{}\n\nModel element `{}`: writes the {} that meet its condition to\n`found_values`, in their order, and their number to `found_count`.",
            q.description
                .clone()
                .unwrap_or_else(|| format!("The query `{}`.", tuml_words(&q.name))),
            q.id,
            tuml_words(&f.attr.name)
        );
        if !q.params.is_empty() {
            s.push('\n');
        }
        for p in &q.params {
            s.push_str(&format!("\n@param {}", self.param_ident(p)));
            if let Some(r) = &p.range {
                s.push_str(&format!(
                    " from {} to {}",
                    words_num(r.min),
                    words_num(r.max)
                ));
            }
        }
        s.push_str(&format!(
            "\n\n@retval {} the values are written",
            self.status(Outcome::Ok)
        ));
        if q.params.iter().any(|p| p.range.is_some()) {
            s.push_str(&format!(
                "\n@retval {} a parameter is outside its range",
                self.status(Outcome::OutOfRange)
            ));
        }
        s.push_str(&format!(
            "\n@retval {} a pointer is NULL",
            self.status(Outcome::InvalidArgument)
        ));
        Ok(s)
    }

    /// A query (step 24): the values of a list that meet a condition, in
    /// their order, copied to the caller's array; the object is unchanged.
    pub(super) fn query(
        &self,
        c: &ClassGen<'_>,
        bq: &bounded::BoundedQuery<'_>,
    ) -> Result<TopLevel, CartridgeError> {
        let q = bq.query;
        let f = list_field(c, &q.id, bq.list)?;
        let (n, count_type) = f.capacity.expect("a list field");
        let var = q.element.clone().unwrap_or_default();
        let mut local = c_ident(&snake(&var));
        if LOCALS.contains(&local.as_str()) {
            local.push_str("_value");
        }
        let item = C::Index {
            array: Box::new(atom(format!("self->{}", f.ident))),
            position: Box::new(atom("position")),
        };
        let (elem, elem_ty) = match &f.ty {
            CTy::Int => (
                C::Cast {
                    type_name: "int32_t".into(),
                    operand: Box::new(item.clone()),
                },
                "int32_t".to_string(),
            ),
            other => (item.clone(), self.scalar_c_type(other)),
        };
        let condition = q
            .condition
            .as_ref()
            .map(|e| self.rewritten(&q.params, std::slice::from_ref(&var), &lower(e)));
        let test = match &condition {
            Some(v) => {
                self.scope
                    .borrow_mut()
                    .push((var.clone(), local.clone(), f.ty.clone()));
                let r = self.cexpr(c, &q.params, &q.id, v, "self->");
                self.scope.borrow_mut().pop();
                let (x, ty, _) = r?;
                if ty != CTy::Bool {
                    return Err(unsupported(&q.id, "a condition is true or false"));
                }
                Some(x)
            }
            None => None,
        };
        let last = n - 1;
        let invalid = self.status(Outcome::InvalidArgument);
        let ok = self.status(Outcome::Ok);
        let null = || atom("\\null");
        let values = || plus(atom("found_values"), paren(range(num(0), num(last))));
        let contract = vec![
            requires(either(
                eq(atom("self"), null()),
                paren(both(
                    builtin("\\valid_read", vec![atom("self")]),
                    call(format!("{}_valid", c.prefix), vec![atom("self")]),
                )),
            )),
            requires(either(
                eq(atom("found_values"), null()),
                builtin("\\valid", vec![values()]),
            )),
            requires(either(
                eq(atom("found_count"), null()),
                builtin("\\valid", vec![atom("found_count")]),
            )),
            requires(implies(
                paren(both(
                    both(ne(atom("self"), null()), ne(atom("found_values"), null())),
                    ne(atom("found_count"), null()),
                )),
                builtin(
                    "\\separated",
                    vec![values(), atom("found_count"), atom("self")],
                ),
            )),
            assigns(vec![
                C::Index {
                    array: Box::new(atom("found_values")),
                    position: Box::new(range(num(0), num(last))),
                },
                atom("*found_count"),
            ]),
            ensures(implies(
                paren(either(
                    either(eq(atom("self"), null()), eq(atom("found_values"), null())),
                    eq(atom("found_count"), null()),
                )),
                eq(atom("\\result"), atom(&invalid)),
            )),
            ensures(implies(
                eq(atom("\\result"), atom(&ok)),
                le(atom("*found_count"), num(n)),
            )),
        ];
        let mut body = vec![declare(false, &self.status_type(), "status", atom(&ok))];
        for p in &q.params {
            if !condition
                .as_ref()
                .is_some_and(|v| procedure::uses_name(v, &p.name))
                && p.range.is_none()
            {
                body.push(expression(C::Cast {
                    type_name: "void".into(),
                    operand: Box::new(atom(self.param_ident(p))),
                }));
            }
        }
        let is_null = |x: &str| paren(binary(BinaryOperator::Equal, atom(x), atom("NULL")));
        let mut range_checks = Vec::new();
        for p in &q.params {
            let Some(r) = &p.range else { continue };
            let name = self.param_ident(p);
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
        let mut alternatives = Vec::new();
        if let Some(out_of_range) = any_of(range_checks) {
            alternatives.push(else_if(
                out_of_range,
                vec![set("status", atom(self.status(Outcome::OutOfRange)))],
            ));
        }
        let mut keep = vec![
            set(
                "found_values[found]",
                atom(format!("self->{}[position]", f.ident)),
            ),
            expression(increment("found")),
        ];
        if let Some(t) = test {
            keep = vec![
                declare(true, &elem_ty, &local, elem),
                if_then(t, keep, Vec::new()),
            ];
        }
        alternatives.push(otherwise(vec![
            declare(false, count_type, "found", atom("0U")),
            Statement::ForStatement {
                annotation: Some(Annotation {
                    clauses: {
                        let (first, last_clause) = position_bounds("position", n);
                        vec![
                            first,
                            invariant(between(num(0), atom("found"), atom("position"))),
                            loop_assigns(vec![
                                atom("position"),
                                atom("found"),
                                C::Index {
                                    array: Box::new(atom("found_values")),
                                    position: Box::new(range(num(0), num(last))),
                                },
                            ]),
                            last_clause,
                        ]
                    },
                }),
                counter_type: count_type.into(),
                counter: "position".into(),
                start: atom("0U"),
                condition: within(&f.count(), n),
                step: increment("position"),
                body: keep,
            },
            set("*found_count", atom("found")),
        ]));
        body.push(if_then(
            any_of(vec![
                is_null("self"),
                is_null("found_values"),
                is_null("found_count"),
            ])
            .expect("three checks"),
            vec![set("status", atom(&invalid))],
            alternatives,
        ));
        body.push(ret("status"));
        Ok(definition(Function {
            documentation: None,
            comment: None,
            contract: Some(Annotation { clauses: contract }),
            r#static: false,
            return_type: self.status_type(),
            name: self.query_function(c, bq),
            parameters: self.query_parameters(c, bq)?,
            body,
        }))
    }

    pub(super) fn event_doc(&self, m: &StateMachine, e: &EventView<'_>, p: &Procedure) -> String {
        let mut text = format!("The event `{}`.", tuml_words(&e.name));
        for t in &e.transitions {
            text.push_str(&format!("\n\n- `{}`", t.id));
            if let Some(d) = &t.description {
                // The description keeps its own line breaks, under the bullet.
                text.push(':');
                for line in doc::lines(d) {
                    text.push_str(&format!("\n  {line}"));
                }
            }
        }
        if !e.params.is_empty() {
            text.push('\n');
            for p in e.params {
                text.push_str(&format!("\n@param {}", self.param_ident(p)));
                if let Some(r) = &p.range {
                    text.push_str(&format!(
                        " from {} to {}",
                        words_num(r.min),
                        words_num(r.max)
                    ));
                }
            }
        }
        // Only the results this event can have.
        let mut results = vec![(
            Outcome::Ok,
            "the event happened; otherwise the object is unchanged",
        )];
        if e.params.iter().any(|p| p.range.is_some()) {
            results.push((Outcome::OutOfRange, "a parameter is outside its range"));
        }
        let sources: BTreeSet<&str> = p.branches.iter().map(|b| b.source.as_str()).collect();
        if m.states.len() > sources.len() {
            results.push((
                Outcome::NotAllowed,
                "the current state has no transition on this event",
            ));
        }
        if procedure::refusable(p) {
            results.push((Outcome::Refused, "no condition holds"));
        }
        results.push((
            Outcome::RuleBroken,
            "the result would break a range or a rule",
        ));
        results.push((Outcome::InvalidArgument, "`self` is NULL"));
        text.push('\n');
        for (outcome, why) in results {
            text.push_str(&format!("\n@retval {} {why}", self.status(outcome)));
        }
        text
    }

    pub(super) fn param_ident(&self, p: &Parameter) -> String {
        let name = c_ident(&snake(&p.name));
        if LOCALS.contains(&name.as_str()) {
            format!("{name}_arg")
        } else {
            name
        }
    }

    pub(super) fn param_c_type(&self, p: &Parameter) -> String {
        match &p.r#type {
            TypeRef::PrimTypeRef {
                prim: PrimType::Int,
            } => "int32_t".to_string(),
            TypeRef::PrimTypeRef {
                prim: PrimType::Bool,
            } => "bool".to_string(),
            TypeRef::EnumTypeRef { target } => self.enum_type(target),
            _ => "int32_t".to_string(),
        }
    }

    /// An event function's parameters: the object, then the event's.
    pub(super) fn event_parameters(&self, c: &ClassGen<'_>, e: &EventView<'_>) -> Vec<String> {
        let mut params = vec![format!("{}_t *self", c.prefix)];
        for p in e.params {
            params.push(format!("{} {}", self.param_c_type(p), self.param_ident(p)));
        }
        params
    }
}
