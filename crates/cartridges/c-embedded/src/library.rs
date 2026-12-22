//! Library functions and calls to bridges and library operations.

use super::syntax::{call as call_of, *};
use super::*;

impl<'a> Gen<'a> {
    /// A library operation: a static function whose body the gate proved to
    /// meet the contract (L.Meets).
    pub(super) fn library_function(
        &self,
        b: &bounded::Bridge<'_>,
    ) -> Result<TopLevel, CartridgeError> {
        let class = bounded::body_class(b.op);
        let scope = ClassGen {
            class: &class,
            prefix: self.prefix.clone(),
            fields: Vec::new(),
            machine: None,
            state_field: String::new(),
            state_type: String::new(),
            events: Vec::new(),
        };
        let element = b.op.id.as_str();
        let params = &b.op.params;
        let mut text =
            b.op.description
                .clone()
                .unwrap_or_else(|| format!("The operation `{}`.", tuml_words(&b.op.name)));
        text.push_str(&format!(
            "\n\nModel element `{}`, a library operation: the gate proved that its\nbody meets the contract, so its results are not checked again.",
            b.op.id
        ));
        let rty = self.bridge_c_type(&b.result);
        let mut sig: Vec<String> = Vec::new();
        for (p, k) in params.iter().zip(&b.kinds) {
            sig.push(format!("{} {}", self.bridge_c_type(k), self.param_ident(p)));
        }
        let (ret_type, out) = if b.op.refuses {
            sig.push(format!("{rty} *result"));
            ("bool".to_string(), "*result")
        } else {
            (rty.clone(), "result")
        };
        if sig.is_empty() {
            sig.push("void".to_string());
        }
        let mut body = Vec::new();
        for p in params {
            let used = b.op.cases.iter().any(|c| {
                c.condition.as_ref().is_some_and(|g| uses_param(g, &p.name))
                    || c.result.as_ref().is_some_and(|v| uses_param(v, &p.name))
            });
            if !used {
                body.push(expression(C::Cast {
                    type_name: "void".into(),
                    operand: Box::new(atom(self.param_ident(p))),
                }));
            }
        }
        if b.op.refuses {
            body.push(declare(false, "bool", "gives", atom("true")));
        } else {
            let zero = match &b.result {
                Kind::IntKind { .. } => "0".to_string(),
                Kind::BoolKind => "false".to_string(),
                Kind::EnumKind { enumeration } => self
                    .model
                    .enums
                    .iter()
                    .find(|x| &x.id == enumeration)
                    .and_then(|x| x.literals.first())
                    .and_then(|l| self.enum_literal(&l.id))
                    .unwrap_or_default(),
            };
            body.push(declare(false, &rty, "result", atom(zero)));
        }
        // The cases in order: `if`, `else if`, then `else` for a case
        // without a condition; a first case without one is the only one.
        let mut chain: Option<(C, Vec<Statement>, Vec<Statement>)> = None;
        for case in &b.op.cases {
            let stmt = match &case.result {
                None => set("gives", atom("false")),
                Some(v) => {
                    let v = self.rewritten(params, &[], &lower(v));
                    let (t, ty, _) = self.cexpr(&scope, params, element, &v, "")?;
                    if ty != cty(&b.result) {
                        return Err(unsupported(element, "a case gives a value of another type"));
                    }
                    set(out, t)
                }
            };
            match (&case.condition, &mut chain) {
                (Some(g), chain) => {
                    let g = self.rewritten(params, &[], &lower(g));
                    let (g, _, _) = self.cexpr(&scope, params, element, &g, "")?;
                    match chain {
                        None => *chain = Some((g, vec![stmt], Vec::new())),
                        Some((_, _, alternatives)) => alternatives.push(else_if(g, vec![stmt])),
                    }
                }
                (None, None) => body.push(stmt),
                (None, Some((_, _, alternatives))) => alternatives.push(otherwise(vec![stmt])),
            }
        }
        if let Some((g, then, alternatives)) = chain {
            body.push(if_then(g, then, alternatives));
        }
        body.push(ret(if b.op.refuses { "gives" } else { "result" }));
        Ok(definition(Function {
            documentation: Some(text),
            comment: None,
            contract: Some(Annotation {
                clauses: self.bridge_clauses(b, true),
            }),
            r#static: true,
            return_type: ret_type,
            name: self.bridge_function(b),
            parameters: sig,
            body,
        }))
    }

    /// A call of an operation's function, after the transition's other
    /// effects: a refusal refuses the event, and a result outside the
    /// contract breaks a rule (the target cannot trust the library).
    pub(super) fn call(
        &self,
        c: &ClassGen<'_>,
        e: &EventView<'_>,
        element: &str,
        call: &Invocation,
    ) -> Result<Vec<Statement>, CartridgeError> {
        let b = self
            .bridges
            .iter()
            .find(|b| b.op.id == call.operation)
            .ok_or_else(|| unsupported(element, format!("no operation {}", call.operation)))?;
        let target = c
            .fields
            .iter()
            .find(|f| f.attr.id == call.attribute && f.capacity.is_none())
            .ok_or_else(|| unsupported(element, format!("{} is not stored", call.attribute)))?;
        let op = c_ident(&snake(&b.op.name));
        let mut s = Vec::new();
        let mut args = Vec::new();
        let uint32 = |x: C| C::Cast {
            type_name: "uint32_t".into(),
            operand: Box::new(x),
        };
        for ((p, k), a) in b.op.params.iter().zip(&b.kinds).zip(&call.arguments) {
            // `_arg` after a name the generated code uses: `median_result`
            // is the result.
            let name = self.param_ident(p);
            if let Some(n) = p.capacity {
                let Value::Field { attribute: attr } = a else {
                    return Err(unsupported(element, "a list is passed as `the L`"));
                };
                let f = list_field(c, element, attr)?;
                // The values, in the parameter's type; the rest is zero.
                let local = format!("{op}_{name}");
                let ty = self.bridge_c_type(k);
                let item = C::Index {
                    array: Box::new(atom(format!("self->{}", f.ident))),
                    position: Box::new(atom("position")),
                };
                let value = if matches!(k, Kind::IntKind { .. }) {
                    C::Cast {
                        type_name: ty.clone(),
                        operand: Box::new(item),
                    }
                } else {
                    item
                };
                let (cap, _) = f.capacity.expect("a list field");
                let zero = if matches!(k, Kind::IntKind { .. }) {
                    "0"
                } else {
                    "false"
                };
                if !matches!(k, Kind::IntKind { .. } | Kind::BoolKind) {
                    return Err(unsupported(
                        element,
                        "lists of enumeration values are not passed to operations yet",
                    ));
                }
                // Within the list's array too, when it is smaller.
                let in_list = binary(
                    BinaryOperator::Less,
                    atom("position"),
                    uint32(atom(format!("self->{}", f.count()))),
                );
                let within = if cap < n {
                    binary(
                        BinaryOperator::And,
                        paren(in_list),
                        paren(binary(
                            BinaryOperator::Less,
                            atom("position"),
                            atom(format!("{cap}U")),
                        )),
                    )
                } else {
                    in_list
                };
                s.push(declare_only(&ty, &format!("{local}[{n}]")));
                s.push(Statement::ForStatement {
                    annotation: Some(Annotation {
                        clauses: {
                            let (first, last) = position_bounds("position", n);
                            vec![
                                first,
                                loop_assigns(vec![
                                    atom("position"),
                                    C::Index {
                                        array: Box::new(atom(local.clone())),
                                        position: Box::new(range(num(0), minus(num(n), num(1)))),
                                    },
                                ]),
                                last,
                            ]
                        },
                    }),
                    counter_type: "uint32_t".into(),
                    counter: "position".into(),
                    start: atom("0U"),
                    condition: binary(
                        BinaryOperator::Less,
                        atom("position"),
                        atom(format!("{n}U")),
                    ),
                    step: increment("position"),
                    body: vec![set(
                        format!("{local}[position]"),
                        C::Conditional {
                            condition: Box::new(paren(within)),
                            chosen: Box::new(value),
                            other: Box::new(atom(zero)),
                        },
                    )],
                });
                args.push(atom(local));
                args.push(uint32(atom(format!("self->{}", f.count()))));
            } else {
                let (x, ty, _) = self.cexpr(c, e.params, element, a, "self->")?;
                if ty != cty(k) {
                    return Err(unsupported(
                        element,
                        "the value does not have the parameter's type",
                    ));
                }
                args.push(x);
            }
        }
        let function = self.bridge_function(b);
        let result = format!("{op}_result");
        let rty = self.bridge_c_type(&b.result);
        // A library operation is proved: only a bridge's result is checked.
        let contract = match (&b.result, &b.op.result.range) {
            _ if !b.op.cases.is_empty() => None,
            (Kind::IntKind { .. }, Some(r)) => {
                let mut checks = Vec::new();
                if r.min > INT32_MIN {
                    checks.push(paren(binary(
                        BinaryOperator::Less,
                        atom(result.clone()),
                        atom(int_lit(r.min).0),
                    )));
                }
                if r.max < INT32_MAX {
                    checks.push(paren(binary(
                        BinaryOperator::Greater,
                        atom(result.clone()),
                        atom(int_lit(r.max).0),
                    )));
                }
                any_of(checks)
            }
            _ => None,
        };
        let store = if target.ty == CTy::Int {
            C::Cast {
                type_name: target.c_type.clone(),
                operand: Box::new(atom(result.clone())),
            }
        } else {
            atom(result.clone())
        };
        let zero = match &b.result {
            Kind::IntKind { .. } => "0".to_string(),
            Kind::BoolKind => "false".to_string(),
            Kind::EnumKind { enumeration } => self
                .model
                .enums
                .iter()
                .find(|x| &x.id == enumeration)
                .and_then(|x| x.literals.first())
                .and_then(|l| self.enum_literal(&l.id))
                .unwrap_or_default(),
        };
        let mut branches = Vec::new();
        if b.op.refuses {
            args.push(atom(format!("&{result}")));
            s.push(declare(false, &rty, &result, atom(zero)));
            branches.push((
                not(call_of(function, args)),
                vec![
                    comment_line(format!(
                        "{} refuses: so does the event.",
                        tuml_words(&b.op.name)
                    )),
                    set("status", atom(self.status(Outcome::Refused))),
                ],
            ));
        } else {
            s.push(declare(true, &rty, &result, call_of(function, args)));
        }
        if let Some(check) = contract {
            branches.push((
                check,
                vec![
                    comment_line(format!(
                        "The library broke the contract of {}.",
                        tuml_words(&b.op.name)
                    )),
                    set("status", atom(self.status(Outcome::RuleBroken))),
                ],
            ));
        }
        let assign = set(format!("next.{}", target.ident), store);
        let mut branches = branches.into_iter();
        match branches.next() {
            None => s.push(assign),
            Some((cond, then)) => {
                let mut alternatives: Vec<Statement> =
                    branches.map(|(cond, then)| else_if(cond, then)).collect();
                alternatives.push(otherwise(vec![assign]));
                s.push(if_then(cond, then, alternatives));
            }
        }
        Ok(s)
    }
}
