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
        (var, start, step, stop, rounds): (&String, &Value, &Value, &Value, i64),
    ) -> Result<(String, CTy, bool), CartridgeError> {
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
            procedure::names(v, &mut |n| {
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
        // The interval of the variable, from the ranges of what it reads.
        let leaf = |x: &Value| match x {
            Value::Field { attribute } => {
                let r = c
                    .fields
                    .iter()
                    .find(|f| f.attr.id == *attribute)?
                    .range
                    .as_ref()?;
                Some(intervals::Iv {
                    lo: r.min,
                    hi: r.max,
                })
            }
            Value::Name { name } => {
                let r = params.iter().find(|p| p.name == *name)?.range.as_ref()?;
                Some(intervals::Iv {
                    lo: r.min,
                    hi: r.max,
                })
            }
            _ => None,
        };
        let ivs = intervals::bound(start, &leaf)
            .and_then(|s0| intervals::rounds(var, s0, step, stop, rounds, &leaf).map(|r| (s0, r)));
        let mut contract = Vec::new();
        if fields {
            contract.push("requires \\valid_read(self)".to_string());
        }
        let mut annotation = vec![format!("loop invariant 0 <= round_index <= {rounds}")];
        if let Some((s0, r)) = ivs {
            contract.push(format!("requires {} <= start <= {}", s0.lo, s0.hi));
            annotation.push(format!(
                "loop invariant {} <= {local} <= {}",
                r.variable.lo, r.variable.hi
            ));
        }
        contract.push("assigns \\nothing".into());
        annotation.push(format!("loop assigns round_index, {local}"));
        annotation.push(format!("loop variant {rounds} - round_index"));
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
        if let Some((_, r)) = ivs
            && r.ends
            && !r.at_stop.empty()
        {
            contract.push(format!(
                "ensures {} <= \\result <= {}",
                r.at_stop.lo, r.at_stop.hi
            ));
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
                        atom(r.at_stop.lo.to_string()),
                    ),
                ],
            });
        }
        body.push(ret(&local));
        let n = self
            .helpers
            .borrow()
            .iter()
            .filter(|(n, _)| n.contains("_rounds_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_rounds_{n}", c.prefix),
            print_function(&helper_function(
                format!("{element}: a value computed in at most {rounds} rounds."),
                contract,
                "int32_t",
                decls,
                body,
            ))?,
        );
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
        (var, list, value): (&String, &String, &Value),
    ) -> Result<(String, CTy, bool), CartridgeError> {
        let f = list_field(c, element, list)?;
        let (n, count_type) = f.capacity.unwrap();
        if f.ty != CTy::Int {
            return Err(unsupported(element, "a sum over a list of integers"));
        }
        let mut names: Vec<&str> = Vec::new();
        procedure::names(value, &mut |x| {
            if x != var && !names.contains(&x) {
                names.push(x);
            }
        });
        let mut args = Vec::new();
        let mut decls = vec![format!("const {}_t *self", c.prefix)];
        // What the caller knows and the loop needs: the count, the range of
        // the elements, and those of the parameters and fields read.
        let mut requires = vec![
            "\\valid_read(self)".to_string(),
            format!("self->{} <= {n}", f.count()),
        ];
        if let Some(r) = &f.range {
            requires.push(format!(
                "\\forall integer i; 0 <= i < self->{} ==> {} <= (int32_t)self->{}[i] <= {}",
                f.count(),
                r.min,
                f.ident,
                r.max
            ));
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
                    requires.push(format!("{} <= {} <= {}", r.min, self.param_ident(p), r.max));
                }
            }
        }
        let mut fields: Vec<&str> = Vec::new();
        fields_read(value, &mut fields);
        for id in fields {
            if let Some(g) = c.fields.iter().find(|g| g.attr.id == id)
                && let Some(r) = &g.range
            {
                requires.push(format!(
                    "{} <= (int32_t)self->{} <= {}",
                    r.min, g.ident, r.max
                ));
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
        let leaf = |x: &Value| {
            let r = match x {
                Value::Name { name } if name == var => f.range.as_ref().map(|r| (r.min, r.max)),
                Value::Field { attribute } => c
                    .fields
                    .iter()
                    .find(|g| g.attr.id == *attribute)?
                    .range
                    .as_ref()
                    .map(|r| (r.min, r.max)),
                Value::Name { name } => params
                    .iter()
                    .find(|p| p.name == *name)?
                    .range
                    .as_ref()
                    .map(|r| (r.min, r.max)),
                _ => None,
            }?;
            Some(intervals::Iv { lo: r.0, hi: r.1 })
        };
        let e = intervals::bound(value, &leaf);
        let mut contract: Vec<String> = requires.iter().map(|r| format!("requires {r}")).collect();
        contract.push("assigns \\nothing".into());
        let mut annotation = vec![format!("loop invariant 0 <= position <= {n}")];
        if let Some(e) = e {
            annotation.push(format!(
                "loop invariant position * ({}) <= sum <= position * ({})",
                e.lo.min(0),
                e.hi.max(0)
            ));
            contract.push(format!(
                "ensures {} <= \\result <= {}",
                n * e.lo.min(0),
                n * e.hi.max(0)
            ));
        }
        annotation.push("loop assigns position, sum".into());
        annotation.push(format!("loop variant {n} - position"));
        let k = self
            .helpers
            .borrow()
            .iter()
            .filter(|(h, _)| h.contains("_sum_of_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_sum_of_{k}", c.prefix),
            print_function(&helper_function(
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
                        vec![
                            declare(true, "int32_t", &local, element_at(&f.ident)),
                            assign("sum", AssignmentOperator::AddTo, b),
                        ],
                    ),
                    ret("sum"),
                ],
            ))?,
        );
        let mut call = vec![pointer(obj)];
        call.extend(args);
        Ok((format!("{name}({})", call.join(", ")), CTy::Int, true))
    }
}
