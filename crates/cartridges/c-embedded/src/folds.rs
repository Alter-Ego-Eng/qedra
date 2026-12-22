//! Values computed by a loop of their own: in rounds, or summed over a
//! list. Each is a static helper with one bounded loop, whose ACSL
//! annotation states the intervals the gate found.

use super::expressions::{fields_read, reads_field};
use super::syntax::*;
use super::*;

impl<'a> Gen<'a> {
    /// A value computed in rounds: a static function with one bounded loop,
    /// called with the object, the names the step and the condition read,
    /// and the start. The variable's interval, as the gate follows the
    /// rounds, is the loop invariant that shows the step never overflows.
    pub(super) fn rounds(
        &self,
        c: &ClassGen<'_>,
        params: &[Parameter],
        element: &str,
        obj: &str,
        v: &Value,
    ) -> Result<(String, CTy, bool), CartridgeError> {
        let Value::Repeat {
            var,
            start,
            step,
            stop,
            rounds,
            start_bounds,
            variable_bounds,
            stop_bounds,
        } = v
        else {
            unreachable!("rounds of a Repeat")
        };
        let rounds = *rounds;
        let (s, st, _) = self.expr(c, params, element, start, obj)?;
        if st != CTy::Int {
            return Err(unsupported(
                element,
                "a value computed in rounds is an integer",
            ));
        }
        // The names read besides the variable and the object, in order.
        let mut names: Vec<&str> = Vec::new();
        for v in [step, stop] {
            procedure::free_names(v, &mut |n| {
                if n != var && !names.contains(&n) {
                    names.push(n);
                }
            });
        }
        // The object only when the step or the condition reads a field.
        let fields = [step, stop].iter().any(|v| reads_field(v));
        let mut args = Vec::new();
        let mut decls = if fields {
            vec![format!("const {}_t *self", c.prefix)]
        } else {
            Vec::new()
        };
        for n in &names {
            let scope = self.scope.borrow();
            if let Some((_, local, ty)) = scope.iter().rev().find(|(v, _, _)| v == n) {
                args.push(local.clone());
                decls.push(format!("{} {local}", self.scalar_c_type(ty)));
            } else {
                let p = params
                    .iter()
                    .find(|p| p.name == *n)
                    .ok_or_else(|| unsupported(element, format!("unknown parameter {n}")))?;
                args.push(self.param_ident(p));
                decls.push(format!("{} {}", self.param_c_type(p), self.param_ident(p)));
            }
        }
        let mut local = c_ident(&snake(var));
        if LOCALS.contains(&local.as_str()) {
            local.push_str("_value");
        }
        decls.push("int32_t start".to_string());
        self.scope
            .borrow_mut()
            .push((var.clone(), local.clone(), CTy::Int));
        let body = self
            .cexpr(c, params, element, step, "self->")
            .and_then(|a| Ok((a, self.cexpr(c, params, element, stop, "self->")?)));
        self.scope.borrow_mut().pop();
        let ((t, tt, _), (u, ut, _)) = body?;
        if tt != CTy::Int || ut != CTy::Bool {
            return Err(unsupported(
                element,
                "a value computed in rounds steps an integer until a condition holds",
            ));
        }
        // The intervals the target's rewrite found (`rewrite::intervals`).
        let ivs = start_bounds.as_ref().zip(variable_bounds.as_ref());
        let mut contract = Vec::new();
        if fields {
            contract.push(readable_self());
        }
        let (first, last) = position_bounds("round_index", rounds);
        let mut annotation = vec![first];
        if let Some((s0, r)) = ivs {
            contract.push(requires(between(num(s0.min), atom("start"), num(s0.max))));
            annotation.push(invariant(between(num(r.min), atom(&local), num(r.max))));
        }
        contract.push(assigns_nothing());
        annotation.push(loop_assigns(vec![atom("round_index"), atom(&local)]));
        annotation.push(last);
        let mut body = vec![
            declare(false, "int32_t", &local, atom("start")),
            Statement::ForStatement {
                annotation: Some(Annotation {
                    clauses: annotation,
                }),
                counter_type: "uint16_t".into(),
                counter: "round_index".into(),
                start: atom("0U"),
                condition: binary(
                    BinaryOperator::Less,
                    atom("round_index"),
                    atom(format!("{rounds}U")),
                ),
                step: increment("round_index"),
                body: vec![
                    Statement::IfStatement {
                        alternatives: Vec::new(),
                        condition: u.clone(),
                        body: vec![Statement::BreakStatement],
                    },
                    assign(&local, AssignmentOperator::Set, t),
                ],
            },
        ];
        // When the rounds end before the maximum (the gate showed it), the
        // result meets the stop condition: stated, and kept so by a branch
        // never taken, for the prover, which does not follow the rounds.
        if ivs.is_some()
            && let Some(at_stop) = stop_bounds
        {
            contract.push(ensures(between(
                num(at_stop.min),
                atom("\\result"),
                num(at_stop.max),
            )));
            body.push(Statement::IfStatement {
                alternatives: Vec::new(),
                condition: C::Unary {
                    operator: UnaryOperator::Not,
                    operand: Box::new(paren(u)),
                },
                body: vec![
                    Statement::CommentStatement {
                        text: format!(
                            "Never taken: the rounds end before {rounds} (the gate follows them)."
                        ),
                    },
                    assign(
                        &local,
                        AssignmentOperator::Set,
                        atom(at_stop.min.to_string()),
                    ),
                ],
            });
        }
        body.push(ret(&local));
        let n = self
            .helpers
            .borrow()
            .iter()
            .filter(|(n, _, _)| n.contains("_rounds_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_rounds_{n}", c.prefix),
            helper_function(
                format!("{element}: a value computed in at most {rounds} rounds."),
                contract,
                "int32_t",
                decls,
                body,
            ),
        )?;
        let mut call = if fields {
            vec![pointer(obj)]
        } else {
            Vec::new()
        };
        call.extend(args);
        call.push(s);
        Ok((format!("{name}({})", call.join(", ")), CTy::Int, true))
    }

    /// A sum over a list: a static function with one bounded loop over the
    /// list, called with the object and the names the value reads. With the
    /// interval of each element's value, the loop invariant bounds the sum,
    /// for Frama-C to prove that it never overflows.
    pub(super) fn accumulate(
        &self,
        c: &ClassGen<'_>,
        params: &[Parameter],
        element: &str,
        obj: &str,
        v: &Value,
    ) -> Result<(String, CTy, bool), CartridgeError> {
        let Value::Accumulate {
            variable: var,
            list,
            value,
            bounds,
            sum_bounds,
        } = v
        else {
            unreachable!("accumulate of an Accumulate")
        };
        let f = list_field(c, element, list)?;
        let (n, count_type) = f.capacity.unwrap();
        if f.ty != CTy::Int {
            return Err(unsupported(element, "a sum over a list of integers"));
        }
        // The names the value reads, besides the variable and those a
        // loop, sum or rounds inside it binds.
        let mut names: Vec<&str> = Vec::new();
        procedure::free_names(value, &mut |x| {
            if x != var && !names.contains(&x) {
                names.push(x);
            }
        });
        let mut args = Vec::new();
        let mut decls = vec![format!("const {}_t *self", c.prefix)];
        // What the caller knows and the loop needs: the count, the range of
        // the elements, and those of the parameters and fields read.
        let mut needs = vec![
            readable_self(),
            requires(le(atom(format!("self->{}", f.count())), num(n))),
        ];
        if let Some(r) = &f.range {
            needs.push(requires(forall(implies(
                lt(le(num(0), atom("i")), atom(format!("self->{}", f.count()))),
                between(
                    num(r.min),
                    int32(atom(format!("self->{}[i]", f.ident))),
                    num(r.max),
                ),
            ))));
        }
        for x in &names {
            let scope = self.scope.borrow();
            if let Some((_, local, ty)) = scope.iter().rev().find(|(v, _, _)| v == x) {
                args.push(local.clone());
                decls.push(format!("{} {local}", self.scalar_c_type(ty)));
            } else {
                let p = params
                    .iter()
                    .find(|p| p.name == *x)
                    .ok_or_else(|| unsupported(element, format!("unknown parameter {x}")))?;
                args.push(self.param_ident(p));
                decls.push(format!("{} {}", self.param_c_type(p), self.param_ident(p)));
                if let Some(r) = &p.range {
                    needs.push(requires(between(
                        num(r.min),
                        atom(self.param_ident(p)),
                        num(r.max),
                    )));
                }
            }
        }
        let mut fields: Vec<&str> = Vec::new();
        fields_read(value, &mut fields);
        for id in fields {
            if let Some(g) = c.fields.iter().find(|g| g.attr.id == id)
                && let Some(r) = &g.range
            {
                needs.push(requires(between(
                    num(r.min),
                    int32(atom(format!("self->{}", g.ident))),
                    num(r.max),
                )));
            }
        }
        let mut local = c_ident(&snake(var));
        if LOCALS.contains(&local.as_str()) {
            local.push_str("_value");
        }
        self.scope
            .borrow_mut()
            .push((var.clone(), local.clone(), CTy::Int));
        let b = self.cexpr(c, params, element, value, "self->");
        self.scope.borrow_mut().pop();
        let (b, bt, _) = b?;
        if bt != CTy::Int {
            return Err(unsupported(
                element,
                "a sum of values that are not integers",
            ));
        }
        // The interval the target's rewrite found (`rewrite::intervals`).
        let e = bounds.as_ref().map(|b| (b.min, b.max));
        let mut contract = needs;
        contract.push(assigns_nothing());
        let (first, last) = position_bounds("position", n);
        let mut annotation = vec![first];
        if let Some(e) = e {
            annotation.push(invariant(between(
                times(atom("position"), paren(num(e.0.min(0)))),
                atom("sum"),
                times(atom("position"), paren(num(e.1.max(0)))),
            )));
        }
        if let Some(total) = sum_bounds {
            contract.push(ensures(between(
                num(total.min),
                atom("\\result"),
                num(total.max),
            )));
        }
        annotation.push(loop_assigns(vec![atom("position"), atom("sum")]));
        annotation.push(last);
        let k = self
            .helpers
            .borrow()
            .iter()
            .filter(|(h, _, _)| h.contains("_sum_of_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_sum_of_{k}", c.prefix),
            helper_function(
                format!("{element}: a sum over {}.", f.attr.id),
                contract,
                "int32_t",
                decls,
                vec![
                    declare(false, "int32_t", "sum", atom("0")),
                    counted(
                        annotation,
                        count_type,
                        within(&f.count(), n),
                        // The element only if the value reads it (MISRA
                        // C:2012 rule 2.2, as for a quantifier).
                        procedure::uses_name(value, var)
                            .then(|| declare(true, "int32_t", &local, element_at(&f.ident)))
                            .into_iter()
                            .chain([assign("sum", AssignmentOperator::AddTo, b)])
                            .collect(),
                    ),
                    ret("sum"),
                ],
            ),
        )?;
        let mut call = vec![pointer(obj)];
        call.extend(args);
        Ok((format!("{name}({})", call.join(", ")), CTy::Int, true))
    }
}
