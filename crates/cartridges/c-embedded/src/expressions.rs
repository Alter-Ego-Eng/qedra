//! C expressions from model values, with the target's rewrites: built as
//! C's metamodel (`model/self/c.tuml`) has them and printed by the printing
//! grammar `model/grammar/c.print.ebnf` (step 54d).

use super::syntax::*;
use super::*;

impl<'a> Gen<'a> {
    /// Add a static function, once: `text` writes its name as `{NAME}`. A
    /// function identical to one already written is not written again; the
    /// name to call is returned.
    /// A value of the model with the C target's rewrites applied
    /// (`model/targets/c.tuml`), read where `params` and `scope` are names.
    pub(super) fn rewritten(&self, params: &[Parameter], scope: &[String], v: &Value) -> Value {
        let names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        rewrite::value_in(self.model, targets::c(), v, &names, scope)
    }

    pub(super) fn helper(&self, name: &str, mut f: Function) -> Result<String, CartridgeError> {
        let text = print_function(&f)?;
        let mut helpers = self.helpers.borrow_mut();
        if let Some((n, _, _)) = helpers
            .iter()
            .find(|(n, t, _)| *n == name || *t == text.replace("{NAME}", n))
        {
            return Ok(n.clone());
        }
        f.name = name.to_string();
        helpers.push((name.to_string(), text.replace("{NAME}", name), f));
        Ok(name.to_string())
    }

    /// The C type of a value of this type in a calculation.
    pub(super) fn scalar_c_type(&self, t: &CTy) -> String {
        match t {
            CTy::Int => "int32_t".to_string(),
            CTy::Bool => "bool".to_string(),
            CTy::Enum(e) => self.enum_type(e),
        }
    }

    /// An expression: its text, printed by the grammar
    /// `model/grammar/c.print.ebnf` (step 54d), its type, and whether it is
    /// a single operand (a name, a literal or a cast) that needs no
    /// parentheses.
    pub(super) fn expr(
        &self,
        c: &ClassGen<'_>,
        params: &[Parameter],
        element: &str,
        e: &Value,
        obj: &str,
    ) -> Result<(String, CTy, bool), CartridgeError> {
        let (x, ty, atomic) = self.cexpr(c, params, element, e, obj)?;
        Ok((print_c(&x)?, ty, atomic))
    }

    /// An expression as C's metamodel has it (`model/self/c.tuml`): every
    /// parenthesis a node, where MISRA C wants one.
    pub(super) fn cexpr(
        &self,
        c: &ClassGen<'_>,
        params: &[Parameter],
        element: &str,
        e: &Value,
        obj: &str,
    ) -> Result<(C, CTy, bool), CartridgeError> {
        let operand = |x: (C, CTy, bool)| if x.2 { x.0 } else { paren(x.0) };
        Ok(match e {
            Value::Constant { value } => {
                let (t, atomic) = int_lit(*value);
                (atom(t), CTy::Int, atomic)
            }
            Value::Truth { value } => (atom(value.to_string()), CTy::Bool, true),
            Value::Literal { literal } => {
                let l = self
                    .enum_literal(literal)
                    .ok_or_else(|| unsupported(element, format!("unknown value {literal}")))?;
                let owner = literal.rsplit_once('.').map_or("", |x| x.0).to_string();
                (atom(l), CTy::Enum(owner), true)
            }
            Value::Field { attribute: attr } => {
                let f = c
                    .fields
                    .iter()
                    .find(|f| f.attr.id == *attr)
                    .ok_or_else(|| unsupported(element, format!("{attr} is not stored")))?;
                match f.ty {
                    CTy::Int => (int32(atom(format!("{obj}{}", f.ident))), CTy::Int, true),
                    _ => (atom(format!("{obj}{}", f.ident)), f.ty.clone(), true),
                }
            }
            // Only in postconditions, which appear in ACSL contracts only.
            Value::Earlier { attribute } => {
                let (now, ty, _) = self.cexpr(
                    c,
                    params,
                    element,
                    &Value::Field {
                        attribute: attribute.clone(),
                    },
                    obj,
                )?;
                (
                    C::Old {
                        inner: Box::new(now),
                    },
                    ty,
                    true,
                )
            }
            Value::Name { name } if self.scope.borrow().iter().any(|(v, _, _)| v == name) => {
                let scope = self.scope.borrow();
                let (_, local, ty) = scope.iter().rev().find(|(v, _, _)| v == name).unwrap();
                (atom(local.clone()), ty.clone(), true)
            }
            Value::Name { name } => {
                let p = params
                    .iter()
                    .find(|p| p.name == *name)
                    .ok_or_else(|| unsupported(element, format!("unknown parameter {name}")))?;
                let ty = match &p.r#type {
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    } => CTy::Int,
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Bool,
                    } => CTy::Bool,
                    TypeRef::EnumTypeRef { target } => CTy::Enum(target.clone()),
                    _ => return Err(unsupported(element, "unsupported parameter type")),
                };
                (atom(self.param_ident(p)), ty, true)
            }
            Value::Unary {
                operator: op,
                operand: x,
            } => {
                let inner = self.cexpr(c, params, element, x, obj)?;
                let ty = inner.1.clone();
                let unary = |operator, x| C::Unary {
                    operator,
                    operand: Box::new(x),
                };
                match op {
                    Operator::Not => (unary(UnaryOperator::Not, operand(inner)), CTy::Bool, false),
                    Operator::Neg => (unary(UnaryOperator::Negate, operand(inner)), ty, false),
                    _ => return Err(unsupported(element, format!("{op:?} on one value"))),
                }
            }
            // `x + 0`, `x - 0`, `x * 1`: left by expanding a call with such
            // an argument; written as `x` (MISRA C:2012 rule 2.2, no dead
            // code).
            Value::Binary {
                operator: Operator::Add | Operator::Sub,
                left: lhs,
                right: rhs,
            } if matches!(rhs.as_ref(), Value::Constant { value: 0 }) => {
                self.cexpr(c, params, element, lhs, obj)?
            }
            Value::Binary {
                operator: Operator::Mul,
                left: lhs,
                right: rhs,
            } if matches!(rhs.as_ref(), Value::Constant { value: 1 }) => {
                self.cexpr(c, params, element, lhs, obj)?
            }
            Value::Binary {
                operator: op,
                left: lhs,
                right: rhs,
            } => {
                let l = self.cexpr(c, params, element, lhs, obj)?;
                let r = self.cexpr(c, params, element, rhs, obj)?;
                use BinaryOperator as B;
                let (sym, ty) = match op {
                    Operator::Add => (B::Add, CTy::Int),
                    Operator::Sub => (B::Sub, CTy::Int),
                    Operator::Mul => (B::Mul, CTy::Int),
                    Operator::Eq => (B::Equal, CTy::Bool),
                    Operator::Ne => (B::NotEqual, CTy::Bool),
                    Operator::Lt => (B::Less, CTy::Bool),
                    Operator::Le => (B::LessOrEqual, CTy::Bool),
                    Operator::Gt => (B::Greater, CTy::Bool),
                    Operator::Ge => (B::GreaterOrEqual, CTy::Bool),
                    Operator::And => (B::And, CTy::Bool),
                    Operator::Or => (B::Or, CTy::Bool),
                    Operator::Not | Operator::Neg => {
                        return Err(unsupported(element, format!("{op:?} on two values")));
                    }
                };
                (binary(sym, operand(l), operand(r)), ty, false)
            }
            Value::Count { list } => {
                let f = list_field(c, element, list)?;
                (int32(atom(format!("{obj}{}", f.count()))), CTy::Int, true)
            }
            // The first or last value, which the gate proved exists (rule
            // R.ListEnd); an empty list still gives the range's lowest value
            // here, so that no read is outside the array.
            Value::Item { list, last } => {
                let f = list_field(c, element, list)?;
                let (n, _) = f.capacity.unwrap();
                let Some(r) = f.range.as_ref() else {
                    return Err(unsupported(
                        element,
                        "the first or last value of a list that is not of integers",
                    ));
                };
                let count = || atom(format!("{obj}{}", f.count()));
                let at = if *last {
                    binary(BinaryOperator::Sub, count(), atom("1U"))
                } else {
                    atom("0U")
                };
                let inside = binary(
                    BinaryOperator::And,
                    paren(binary(BinaryOperator::Less, atom("0U"), count())),
                    paren(binary(
                        BinaryOperator::LessOrEqual,
                        count(),
                        atom(format!("{n}U")),
                    )),
                );
                let item = int32(C::Index {
                    array: Box::new(atom(format!("{obj}{}", f.ident))),
                    position: Box::new(at),
                });
                (
                    paren(C::Conditional {
                        condition: Box::new(paren(inside)),
                        chosen: Box::new(item),
                        other: Box::new(atom(int_lit(r.min).0)),
                    }),
                    CTy::Int,
                    true,
                )
            }
            // `bounded::recursion` refuses operations that call themselves
            // before anything is lowered.
            Value::Accumulate { .. } => text(self.accumulate(c, params, element, obj, e)?),
            Value::Repeat { .. } => text(self.rounds(c, params, element, obj, e)?),
            Value::Apply { operation, .. } => {
                return Err(unsupported(
                    element,
                    format!("{operation} calls itself, which C targets refuse"),
                ));
            }
            Value::Total { .. }
            | Value::Pick { .. }
            | Value::Exists { .. }
            | Value::ForAll { .. } => {
                return Err(unsupported(
                    element,
                    "a list read without a loop (`model/targets/c.tuml` writes quantifiers as loops)",
                ));
            }
            Value::Loop {
                fold: Fold::Sum,
                list,
                ..
            } => {
                let f = list_field(c, element, list)?;
                let (n, count_type) = f.capacity.unwrap();
                let name = format!("{}_{}_sum", c.prefix, f.ident);
                let (min, max) = f.range.as_ref().map_or((0, 0), |r| (r.min, r.max));
                let (lo, hi) = f
                    .range
                    .as_ref()
                    .map_or((0, 0), |r| (storage(r).1, storage(r).2));
                let count = f.count();
                let inside = || paren(all_within(&count, n, &f.ident, min, max));
                let (first, last) = position_bounds("position", n);
                let name = self.helper(
                    &name,
                    helper_function(
                        format!(
                            "{}: the sum of its values, which the gate proved fits (rule R.Aggregate).",
                            f.attr.id
                        ),
                        vec![
                            readable_self(),
                            assigns_nothing(),
                            ensures(implies(
                                inside(),
                                between(
                                    times(atom(format!("self->{count}")), num(min)),
                                    atom("\\result"),
                                    times(atom(format!("self->{count}")), num(max)),
                                ),
                            )),
                        ],
                        "int32_t",
                        vec![format!("const {}_t *self", c.prefix)],
                        vec![
                            declare(false, "int32_t", "sum", atom("0")),
                            counted(
                                vec![
                                    first,
                                    invariant(le(atom("position"), atom(format!("self->{count}")))),
                                    invariant(between(
                                        times(atom("position"), num(lo)),
                                        atom("sum"),
                                        times(atom("position"), num(hi)),
                                    )),
                                    invariant(implies(
                                        inside(),
                                        between(
                                            times(atom("position"), num(min)),
                                            atom("sum"),
                                            times(atom("position"), num(max)),
                                        ),
                                    )),
                                    loop_assigns(vec![atom("position"), atom("sum")]),
                                    last,
                                ],
                                count_type,
                                within(&count, n),
                                vec![assign(
                                    "sum",
                                    AssignmentOperator::AddTo,
                                    element_at(&f.ident),
                                )],
                            ),
                            ret("sum"),
                        ],
                    ),
                )?;
                (call(name, vec![atom(pointer(obj))]), CTy::Int, true)
            }
            Value::Loop {
                fold: fold @ (Fold::Largest | Fold::Smallest),
                list,
                start,
                ..
            } => {
                let f = list_field(c, element, list)?;
                let (n, count_type) = f.capacity.unwrap();
                let largest = *fold == Fold::Largest;
                let op = if largest { "largest" } else { "smallest" };
                let empty =
                    start.ok_or_else(|| unsupported(element, "a loop without its start"))?;
                let name = format!("{}_{}_{op}", c.prefix, f.ident);
                let (min, max) = f.range.as_ref().map_or((0, 0), |r| (r.min, r.max));
                let (lo, hi) = f
                    .range
                    .as_ref()
                    .map_or((0, 0), |r| (storage(r).1, storage(r).2));
                let count = f.count();
                let inside = || paren(all_within(&count, n, &f.ident, min, max));
                let (first, last) = position_bounds("position", n);
                let name = self.helper(
                    &name,
                    helper_function(
                        format!(
                            "{}: the {op} of its values, {empty} when it has none.",
                            f.attr.id
                        ),
                        vec![
                            readable_self(),
                            assigns_nothing(),
                            ensures(implies(
                                inside(),
                                between(num(min), atom("\\result"), num(max)),
                            )),
                        ],
                        "int32_t",
                        vec![format!("const {}_t *self", c.prefix)],
                        vec![
                            declare(false, "int32_t", "best", atom(empty.to_string())),
                            counted(
                                vec![
                                    first,
                                    invariant(le(atom("position"), atom(format!("self->{count}")))),
                                    invariant(between(
                                        num(lo.min(empty)),
                                        atom("best"),
                                        num(hi.max(empty)),
                                    )),
                                    invariant(implies(
                                        inside(),
                                        between(num(min), atom("best"), num(max)),
                                    )),
                                    loop_assigns(vec![atom("position"), atom("best")]),
                                    last,
                                ],
                                count_type,
                                within(&count, n),
                                vec![
                                    declare(false, "int32_t", "value", element_at(&f.ident)),
                                    Statement::IfStatement {
                                        alternatives: Vec::new(),
                                        condition: binary(
                                            if largest {
                                                BinaryOperator::Greater
                                            } else {
                                                BinaryOperator::Less
                                            },
                                            atom("value"),
                                            atom("best"),
                                        ),
                                        body: vec![assign(
                                            "best",
                                            AssignmentOperator::Set,
                                            atom("value"),
                                        )],
                                    },
                                ],
                            ),
                            ret("best"),
                        ],
                    ),
                )?;
                (call(name, vec![atom(pointer(obj))]), CTy::Int, true)
            }
            Value::Choice {
                condition,
                chosen,
                other,
            } => {
                let k = self.cexpr(c, params, element, condition, obj)?;
                let a = self.cexpr(c, params, element, chosen, obj)?;
                let b = self.cexpr(c, params, element, other, obj)?;
                if a.1 != b.1 {
                    return Err(unsupported(element, "a choice between values of two types"));
                }
                let ty = a.1.clone();
                (
                    paren(C::Conditional {
                        condition: Box::new(operand(k)),
                        chosen: Box::new(operand(a)),
                        other: Box::new(operand(b)),
                    }),
                    ty,
                    true,
                )
            }
            Value::Element { .. } => {
                return Err(unsupported(element, "lists are not unrolled on C targets"));
            }
            Value::Loop {
                fold,
                variable,
                list,
                condition,
                captured,
                ..
            } => {
                let (Some(var), Some(body)) = (variable, condition) else {
                    return Err(unsupported(element, "a loop without its condition"));
                };
                let exists = *fold == Fold::Any;
                let f = list_field(c, element, list)?;
                let (n, count_type) = f.capacity.unwrap();
                // What the condition reads besides the object, as the
                // rewrite states it: event parameters, then the elements of
                // enclosing loops.
                let mut args = Vec::new();
                let mut decls = vec![format!("const {}_t *self", c.prefix)];
                for n in captured {
                    let scope = self.scope.borrow();
                    if let Some((_, local, ty)) = scope.iter().rev().find(|(v, _, _)| v == n) {
                        args.push(local.clone());
                        decls.push(format!("{} {local}", self.scalar_c_type(ty)));
                    } else {
                        let p = params.iter().find(|p| p.name == *n).ok_or_else(|| {
                            unsupported(element, format!("unknown parameter {n}"))
                        })?;
                        args.push(self.param_ident(p));
                        decls.push(format!("{} {}", self.param_c_type(p), self.param_ident(p)));
                    }
                }
                let mut local = c_ident(&snake(var));
                if LOCALS.contains(&local.as_str()) {
                    local.push_str("_value");
                }
                let (elem, elem_ty) = match &f.ty {
                    CTy::Int => (element_at(&f.ident), "int32_t".to_string()),
                    other => (
                        C::Index {
                            array: Box::new(atom(format!("self->{}", f.ident))),
                            position: Box::new(atom("position")),
                        },
                        self.scalar_c_type(other),
                    ),
                };
                self.scope
                    .borrow_mut()
                    .push((var.clone(), local.clone(), f.ty.clone()));
                let b = self.cexpr(c, params, element, body, "self->");
                self.scope.borrow_mut().pop();
                let (b, bt, atomic) = b?;
                let b = if atomic { b } else { paren(b) };
                if bt != CTy::Bool {
                    return Err(unsupported(element, "a condition is true or false"));
                }
                let (flag, start, cond) = if exists {
                    (
                        "found",
                        "false",
                        C::Unary {
                            operator: UnaryOperator::Not,
                            operand: Box::new(atom("found")),
                        },
                    )
                } else {
                    // Not `all`: cppcheck reads `al` as a literal with an
                    // `l` suffix (MISRA C:2012 rule 7.3).
                    ("every", "true", atom("every"))
                };
                let what = if exists {
                    format!("whether some value of {} meets the condition", f.attr.id)
                } else {
                    format!("whether every value of {} meets the condition", f.attr.id)
                };
                // Numbered after the helpers its condition calls, which come
                // first: a loop inside another has a function of its own.
                let name = format!(
                    "{}_{}_{}",
                    c.prefix,
                    if exists { "exists" } else { "for_each" },
                    self.helpers
                        .borrow()
                        .iter()
                        .filter(|(n, _, _)| n.contains("_exists_") || n.contains("_for_each_"))
                        .count()
                        + 1
                );
                let name = self.helper(
                    &name,
                    helper_function(
                        format!("{what}."),
                        vec![readable_self(), assigns_nothing()],
                        "bool",
                        decls,
                        vec![
                            declare(false, "bool", flag, atom(start)),
                            counted(
                                {
                                    let (first, last) = position_bounds("position", n);
                                    vec![
                                        first,
                                        loop_assigns(vec![atom("position"), atom(flag)]),
                                        last,
                                    ]
                                },
                                count_type,
                                binary(BinaryOperator::And, within(&f.count(), n), cond),
                                // The element only if the condition reads
                                // it: an unused local is dead code (MISRA
                                // C:2012 rule 2.2) and a compiler warning.
                                procedure::uses_name(body, var)
                                    .then(|| declare(true, &elem_ty, &local, elem))
                                    .into_iter()
                                    .chain([assign(flag, AssignmentOperator::Set, b)])
                                    .collect(),
                            ),
                            ret(flag),
                        ],
                    ),
                )?;
                let mut arguments = vec![atom(pointer(obj))];
                arguments.extend(args.into_iter().map(atom));
                (call(name, arguments), CTy::Bool, true)
            }
            Value::Length { .. } | Value::Contains { .. } => {
                return Err(unsupported(
                    element,
                    "text is not supported on embedded targets",
                ));
            }
            Value::Fraction { .. } => {
                return Err(unsupported(
                    element,
                    "decimals are not supported on embedded targets",
                ));
            }
            Value::Text { .. } => {
                return Err(unsupported(
                    element,
                    "text is not supported on embedded targets",
                ));
            }
        })
    }
}

/// The fields a value reads, once each.
pub(super) fn fields_read<'v>(v: &'v Value, out: &mut Vec<&'v str>) {
    if let Value::Field { attribute } = v
        && !out.contains(&attribute.as_str())
    {
        out.push(attribute);
    }
    for x in v.children() {
        fields_read(x, out);
    }
}

/// Whether a value reads a field of the object.
pub(super) fn reads_field(v: &Value) -> bool {
    matches!(
        v,
        Value::Field { .. }
            | Value::Count { .. }
            | Value::Total { .. }
            | Value::Pick { .. }
            | Value::Item { .. }
    ) || v.children().into_iter().any(reads_field)
}
