//! Queries, calls and library functions.

use super::*;

impl<'a> Core<'a> {
    /// A query (step 24): a method giving the elements of a list that meet
    /// its condition, as an iterator (no storage is needed).
    pub(super) fn query(
        &self,
        c: &BoundedClass<'_>,
        bq: &bounded::BoundedQuery<'_>,
    ) -> Result<Vec<Item>, CartridgeError> {
        let q = bq.query;
        let list = self.list(c, &q.id, bq.list)?;
        let int = matches!(list.kind, Kind::IntKind { .. });
        let (elements, item) = if int {
            ("ints", "i32".to_string())
        } else {
            ("items", rust_type(self.model, &list.kind))
        };
        let element = q.element.clone().unwrap_or_default();
        let condition = q.condition.as_ref().map(lower);
        let mut params = vec!["&self".to_string()];
        for (p, k) in q.params.iter().zip(&bq.kinds) {
            let used = condition
                .as_ref()
                .is_some_and(|v| procedure::uses_name(v, &p.name));
            let name = if used {
                local(&p.name)
            } else {
                format!("_{}", local(&p.name))
            };
            params.push(format!("{name}: {}", self.param_type(k)));
            self.scope.borrow_mut().push((p.name.clone(), ty(k)));
        }
        self.scope
            .borrow_mut()
            .push((element.clone(), ty(&list.kind)));
        let filter = condition
            .as_ref()
            .map(|v| self.expr(c, None, &q.id, v, "self"));
        {
            let mut sc = self.scope.borrow_mut();
            let keep = sc.len() - q.params.len() - 1;
            sc.truncate(keep);
        }
        let mut text = q
            .description
            .clone()
            .unwrap_or_else(|| format!("The query `{}`.", words(&q.name)));
        text.push_str(&format!("\n\nModel element `{}`.", q.id));
        // A parameter's range is a precondition: outside it, the query is
        // refused, as an event is.
        let ranged: Vec<(String, i64, i64)> = q
            .params
            .iter()
            .zip(&bq.kinds)
            .filter_map(|(p, k)| match k {
                Kind::IntKind { range: r } => Some((local(&p.name), r.min, r.max)),
                _ => None,
            })
            .collect();
        if !ranged.is_empty() {
            text.push_str(&format!(
                "\n\n# Errors\n\n`Refusal::{}` if a parameter is outside its range.",
                refusal_name(Outcome::OutOfRange)
            ));
        }
        let mut body = Vec::new();
        for (name, min, max) in &ranged {
            body.extend(chain(
                vec![(
                    vec![format!(
                        "!({}..={}).contains(&{name})",
                        qed_cartridge_api::rust::int(*min),
                        qed_cartridge_api::rust::int(*max)
                    )],
                    vec![line(format!(
                        "return Err(Refusal::{});",
                        refusal_name(Outcome::OutOfRange)
                    ))],
                )],
                None,
            ));
        }
        let field = ident(&snake(&list.attr.name));
        let mut links = vec![format!("{elements}()")];
        if let (Some(f), Some(v)) = (filter, &condition) {
            let (text, t, _) = f?;
            if t != Ty::Bool {
                return Err(unsupported(&q.id, "a condition is true or false"));
            }
            body.extend(lines(&self.bindings(c, &[v], "self"), 8));
            links.push(format!("filter(move |&{}| {text})", local(&element)));
        }
        // As rustfmt lays out a chain: at the start of a line the short
        // root `self` takes its field; inside `Ok(…)` it does not.
        body.push(if ranged.is_empty() {
            method_chain(None, format!("self.{field}"), links, None)
        } else {
            links.insert(0, field);
            method_chain(Some("Ok("), "self", links, Some(")"))
        });
        Ok(vec![
            Item::Blank,
            function(
                Some(text),
                &[],
                format!("pub fn {}", ident(&snake(&q.name))),
                params,
                Some(if ranged.is_empty() {
                    format!("impl Iterator<Item = {item}> + '_")
                } else {
                    format!("Result<impl Iterator<Item = {item}> + '_, Refusal>")
                }),
                body,
            ),
        ])
    }

    /// A call of an operation of `Library`, setting an attribute of `next`:
    /// refused if the operation refuses, and the result checked against the
    /// contract, which the target cannot trust the library to meet.
    pub(super) fn call(
        &self,
        c: &BoundedClass<'_>,
        e: &Event<'_>,
        element: &str,
        call: &Invocation,
    ) -> Result<String, CartridgeError> {
        let b = self
            .bridges
            .iter()
            .find(|b| b.op.id == call.operation)
            .ok_or_else(|| unsupported(element, format!("no operation {}", call.operation)))?;
        let target = c
            .values
            .iter()
            .find(|v| v.attr.id == call.attribute && v.capacity.is_none())
            .ok_or_else(|| unsupported(element, format!("{} is not stored", call.attribute)))?;
        let mut args = Vec::new();
        for ((p, k), a) in b.op.params.iter().zip(&b.kinds).zip(&call.arguments) {
            if p.capacity.is_some() {
                let Value::Field { attribute: attr } = a else {
                    return Err(unsupported(element, "a list is passed as `the L`"));
                };
                let list = self.list(c, element, attr)?;
                let items = if matches!(k, Kind::IntKind { .. }) {
                    "ints"
                } else {
                    "items"
                };
                args.push(format!("self.{}.{items}()", ident(&snake(&list.attr.name))));
            } else {
                let (text, t, _) = self.expr(c, Some(e), element, a, "self")?;
                if t != ty(k) {
                    return Err(unsupported(
                        element,
                        "the value does not have the parameter's type",
                    ));
                }
                args.push(text);
            }
        }
        let op = ident(&snake(&b.op.name));
        let call = format!("{op}({})", args.join(", "));
        // A library operation is a function of the crate; a bridge, a method
        // of the integrator's library.
        let proved = !b.op.cases.is_empty();
        let receiver = if proved { "" } else { "library." };
        let value = if b.op.refuses {
            let refused = format!("ok_or(Refusal::{})?", refusal_name(Outcome::Refused));
            // As rustfmt does: a chain longer than 60 characters, one call per line.
            if format!("{receiver}{call}.{refused};").len() > 60 {
                if proved {
                    format!("{call}\n                .{refused}")
                } else {
                    format!("library\n                .{call}\n                .{refused}")
                }
            } else {
                format!("{receiver}{call}.{refused}")
            }
        } else {
            format!("{receiver}{call}")
        };
        let field = ident(&snake(&target.attr.name));
        let mut s = String::new();
        match (&b.result, &b.op.result.range) {
            (Kind::IntKind { .. }, Some(_)) if proved => {
                // The gate proved the result within the contract (L.Meets).
                let local = format!("{}_result", snake(&b.op.name));
                s.push_str(&statement(12, &format!("let {local} = "), &value, ";"));
                s.push_str(&format!("            next.{field} = fit({local})?;\n"));
            }
            (Kind::IntKind { .. }, Some(r)) => {
                let local = format!("{}_result", snake(&b.op.name));
                s.push_str(&statement(12, &format!("let {local} = "), &value, ";"));
                s.push_str(&format!(
                    "            // The contract of {}: from {} to {}.\n            if !({}..={}).contains(&{local}) {{\n                return Err(Refusal::{});\n            }}\n",
                    words(&b.op.name),
                    words_num(r.min),
                    words_num(r.max),
                    int(r.min),
                    int(r.max),
                    refusal_name(Outcome::RuleBroken)
                ));
                s.push_str(&format!("            next.{field} = fit({local})?;\n"));
            }
            _ => s.push_str(&statement(12, &format!("next.{field} = "), &value, ";")),
        }
        Ok(s)
    }

    /// A library operation: a function whose body the gate proved to meet the
    /// contract (L.Meets).
    pub(super) fn library_function(
        &self,
        b: &bounded::Bridge<'_>,
    ) -> Result<String, CartridgeError> {
        let class = bounded::body_class(b.op);
        let scope = BoundedClass {
            class: &class,
            values: Vec::new(),
            machine: None,
            events: Vec::new(),
        };
        let element = b.op.id.as_str();
        let mut text =
            b.op.description
                .clone()
                .unwrap_or_else(|| format!("The operation `{}`.", words(&b.op.name)));
        text.push_str(&format!(
            "\n\nModel element `{}`, a library operation: the gate proved that its\nbody meets the contract, so its results are not checked again.",
            b.op.id
        ));
        let mut params = Vec::new();
        for (p, k) in b.op.params.iter().zip(&b.kinds) {
            self.scope.borrow_mut().push((p.name.clone(), ty(k)));
            let used = b.op.cases.iter().any(|c| {
                c.condition
                    .as_ref()
                    .is_some_and(|g| bounded::uses_param(g, &p.name))
                    || c.result
                        .as_ref()
                        .is_some_and(|v| bounded::uses_param(v, &p.name))
            });
            let name = if used {
                local(&p.name)
            } else {
                format!("_{}", local(&p.name))
            };
            params.push(format!("{name}: {}", self.bridge_type(k)));
        }
        let result = self.bridge_type(&b.result);
        let ret = if b.op.refuses {
            format!(" -> {}", qed_cartridge_api::rust::optional(&result))
        } else {
            format!(" -> {result}")
        };
        let mut s = String::from("\n");
        s.push_str(&doc::rust(&text, ""));
        s.push_str(&signature_end(
            0,
            &format!("fn {}", ident(&snake(&b.op.name))),
            &params,
            &ret,
            " {",
        ));
        let body = (|| -> Result<String, CartridgeError> {
            let mut s = String::new();
            // As clippy asks: `if !c { a } else { b }` is `if c { b } else { a }`.
            // Each case as (condition, result).
            let mut cases: Vec<(Option<Value>, Option<Value>)> =
                b.op.cases
                    .iter()
                    .map(|k| {
                        (
                            k.condition.as_ref().map(lower),
                            k.result.as_ref().map(lower),
                        )
                    })
                    .collect();
            if let [first, last] = cases.as_mut_slice()
                && last.0.is_none()
                && let Some(g) = &first.0
            {
                let positive = match g {
                    Value::Unary {
                        operator: Operator::Not,
                        operand,
                    } => Some(operand.as_ref().clone()),
                    Value::Binary {
                        operator: Operator::Ne,
                        left,
                        right,
                    } => Some(Value::Binary {
                        operator: Operator::Eq,
                        left: left.clone(),
                        right: right.clone(),
                    }),
                    Value::Binary {
                        operator,
                        left,
                        right,
                    } => match range_test(operator, left, right) {
                        Some((false, x, lo, hi)) => Some(Value::Binary {
                            operator: Operator::And,
                            left: Box::new(Value::Binary {
                                operator: Operator::Ge,
                                left: Box::new(x.clone()),
                                right: Box::new(Value::Constant { value: lo }),
                            }),
                            right: Box::new(Value::Binary {
                                operator: Operator::Le,
                                left: Box::new(x.clone()),
                                right: Box::new(Value::Constant { value: hi }),
                            }),
                        }),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(p) = positive {
                    std::mem::swap(&mut first.1, &mut last.1);
                    first.0 = Some(p);
                }
            }
            let last = cases.len() - 1;
            for (i, case) in cases.iter().enumerate() {
                let value = match &case.1 {
                    None => "None".to_string(),
                    Some(v) => {
                        let (t, vt, _) = self.expr(&scope, None, element, v, "")?;
                        if vt != ty(&b.result) {
                            return Err(unsupported(
                                element,
                                "a case gives a value of another type",
                            ));
                        }
                        if b.op.refuses {
                            format!("Some({t})")
                        } else {
                            t
                        }
                    }
                };
                match &case.0 {
                    Some(g) => {
                        let (gt, _, _) = self.expr(&scope, None, element, g, "")?;
                        let open = if i == 0 { "if" } else { "} else if" };
                        s.push_str(&format!("    {open} {gt} {{\n        {value}\n"));
                    }
                    None if i == 0 => s.push_str(&format!("    {value}\n")),
                    None => s.push_str(&format!("    }} else {{\n        {value}\n    }}\n")),
                }
                if i == last && case.0.is_some() {
                    s.push_str("    }\n");
                }
            }
            Ok(s)
        })();
        let n = b.op.params.len();
        {
            let mut sc = self.scope.borrow_mut();
            let keep = sc.len() - n;
            sc.truncate(keep);
        }
        s.push_str(&body?);
        s.push_str("}\n");
        Ok(s)
    }
}
