//! C expressions from model values, with the target's rewrites: built as
//! C's metamodel (`model/self/c.tuml`) has them and printed by the printing
//! grammar `model/grammar/c.print.ebnf` (step 54d).

use std::sync::LazyLock;

use qed_model::c::{BinaryOperator, Expression as C, UnaryOperator};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;

use super::*;

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "c.print",
        include_str!("../../../../model/grammar/c.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/c.print.ebnf: {e}"))
});

/// An expression as C text.
fn print_c(x: &C) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(x)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))?;
    qed_model::grammar::unparse::print(&GRAMMAR, "expression", &value)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))
}

fn atom(text: impl Into<String>) -> C {
    C::Atom { text: text.into() }
}

fn paren(x: C) -> C {
    C::Paren { inner: Box::new(x) }
}

/// `(int32_t)x`: a stored value read for a calculation.
fn int32(x: C) -> C {
    C::Cast {
        type_name: "int32_t".into(),
        operand: Box::new(x),
    }
}

fn binary(operator: BinaryOperator, left: C, right: C) -> C {
    C::Binary {
        operator,
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn call(function: String, arguments: Vec<C>) -> C {
    C::Call {
        function,
        arguments,
    }
}

/// A call already written as text (a helper of slice 2 of step 54d).
fn text((t, ty, atomic): (String, CTy, bool)) -> (C, CTy, bool) {
    (atom(t), ty, atomic)
}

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

    pub(super) fn helper(&self, name: &str, text: String) -> String {
        let mut helpers = self.helpers.borrow_mut();
        if let Some((n, _)) = helpers
            .iter()
            .find(|(n, t)| *n == name || *t == text.replace("{NAME}", n))
        {
            return n.clone();
        }
        helpers.push((name.to_string(), text.replace("{NAME}", name)));
        name.to_string()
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
    fn cexpr(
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
            Value::Accumulate {
                variable,
                list,
                value,
            } => text(self.accumulate(c, params, element, obj, (variable, list, value))?),
            Value::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
            } => text(self.rounds(c, params, element, obj, (var, start, step, stop, *rounds))?),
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
                let name = self.helper(
                    &name,
                    format!(
                        "\n/* {}: the sum of its values, which the gate proved fits (rule R.Aggregate). */\n/*@ requires \\valid_read(self);\n    assigns \\nothing;\n    ensures ({inside}) ==> self->{count} * {min} <= \\result <= self->{count} * {max}; */\nstatic int32_t {{NAME}}(const {}_t *self)\n{{\n    int32_t sum = 0;\n    /*@ loop invariant 0 <= position <= {n};\n        loop invariant position <= self->{count};\n        loop invariant position * {lo} <= sum <= position * {hi};\n        loop invariant ({inside}) ==> position * {min} <= sum <= position * {max};\n        loop assigns position, sum;\n        loop variant {n} - position; */\n    for ({count_type} position = 0U; (position < self->{}) && (position < {n}U); position++) {{\n        sum += (int32_t)self->{}[position];\n    }}\n    return sum;\n}}\n",
                        f.attr.id,
                        c.prefix,
                        f.count(),
                        f.ident,
                        lo = f.range.as_ref().map_or(0, |r| storage(r).1),
                        hi = f.range.as_ref().map_or(0, |r| storage(r).2),
                        min = f.range.as_ref().map_or(0, |r| r.min),
                        max = f.range.as_ref().map_or(0, |r| r.max),
                        count = f.count(),
                        inside = format!(
                            "self->{c} <= {n} && \\forall integer i; 0 <= i < self->{c} ==> {} <= self->{}[i] <= {}",
                            f.range.as_ref().map_or(0, |r| r.min),
                            f.ident,
                            f.range.as_ref().map_or(0, |r| r.max),
                            c = f.count()
                        ),
                    ),
                );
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
                let name = self.helper(
                    &name,
                    format!(
                        "\n/* {}: the {op} of its values, {empty} when it has none. */\n/*@ requires \\valid_read(self);\n    assigns \\nothing;\n    ensures ({inside}) ==> {min} <= \\result <= {max}; */\nstatic int32_t {{NAME}}(const {}_t *self)\n{{\n    int32_t best = {empty};\n    /*@ loop invariant 0 <= position <= {n};\n        loop invariant position <= self->{count};\n        loop invariant {least} <= best <= {most};\n        loop invariant ({inside}) ==> {min} <= best <= {max};\n        loop assigns position, best;\n        loop variant {n} - position; */\n    for ({count_type} position = 0U; (position < self->{count}) && (position < {n}U); position++) {{\n        int32_t value = (int32_t)self->{}[position];\n        if (value {keep} best) {{\n            best = value;\n        }}\n    }}\n    return best;\n}}\n",
                        f.attr.id,
                        c.prefix,
                        f.ident,
                        keep = if largest { ">" } else { "<" },
                        least = lo.min(empty),
                        most = hi.max(empty),
                        count = f.count(),
                        inside = format!(
                            "self->{c} <= {n} && \\forall integer i; 0 <= i < self->{c} ==> {min} <= self->{}[i] <= {max}",
                            f.ident,
                            c = f.count()
                        ),
                    ),
                );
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
                let name = format!(
                    "{}_{}_{}",
                    c.prefix,
                    if exists { "exists" } else { "for_each" },
                    self.helpers
                        .borrow()
                        .iter()
                        .filter(|(n, _)| n.contains("_exists_") || n.contains("_for_each_"))
                        .count()
                        + 1
                );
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
                    CTy::Int => (
                        format!("(int32_t)self->{}[position]", f.ident),
                        "int32_t".to_string(),
                    ),
                    other => (
                        format!("self->{}[position]", f.ident),
                        self.scalar_c_type(other),
                    ),
                };
                self.scope
                    .borrow_mut()
                    .push((var.clone(), local.clone(), f.ty.clone()));
                let b = self.expr(c, params, element, body, "self->");
                self.scope.borrow_mut().pop();
                let (b, bt, atomic) = b?;
                let b = if atomic { b } else { format!("({b})") };
                if bt != CTy::Bool {
                    return Err(unsupported(element, "a condition is true or false"));
                }
                let (flag, start, cond) = if exists {
                    ("found", "false", "!found")
                } else {
                    // Not `all`: cppcheck reads `al` as a literal with an
                    // `l` suffix (MISRA C:2012 rule 7.3).
                    ("every", "true", "every")
                };
                let what = if exists {
                    format!("whether some value of {} meets the condition", f.attr.id)
                } else {
                    format!("whether every value of {} meets the condition", f.attr.id)
                };
                let name = self.helper(
                    &name,
                    format!(
                        "\n/* {what}. */\n/*@ requires \\valid_read(self);\n    assigns \\nothing; */\nstatic bool {{NAME}}({})\n{{\n    bool {flag} = {start};\n    /*@ loop invariant 0 <= position <= {n};\n        loop assigns position, {flag};\n        loop variant {n} - position; */\n    for ({count_type} position = 0U; (position < self->{}) && (position < {n}U) && {cond}; position++) {{\n        const {elem_ty} {local} = {elem};\n        {flag} = {b};\n    }}\n    return {flag};\n}}\n",
                        decls.join(", "),
                        f.count(),
                    ),
                );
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

    /// A value computed in rounds: a static function with one bounded loop,
    /// called with the object, the names the step and the condition read,
    /// and the start. The variable's interval, as the gate follows the
    /// rounds, is the loop invariant that shows the step never overflows.
    fn rounds(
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
            .expr(c, params, element, step, "self->")
            .and_then(|a| Ok((a, self.expr(c, params, element, stop, "self->")?)));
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
        let (from, invariant) = ivs.map_or((String::new(), String::new()), |(s0, r)| {
            (
                format!("requires {} <= start <= {};\n    ", s0.lo, s0.hi),
                format!(
                    "\n        loop invariant {} <= {local} <= {};",
                    r.variable.lo, r.variable.hi
                ),
            )
        });
        // When the rounds end before the maximum (the gate showed it), the
        // result meets the stop condition: stated, and kept so by a branch
        // never taken, for the prover, which does not follow the rounds.
        let (ensures, after) = match ivs {
            Some((_, r)) if r.ends && !r.at_stop.empty() => (
                format!(
                    "\n    ensures {} <= \\result <= {};",
                    r.at_stop.lo, r.at_stop.hi
                ),
                format!(
                    "    if (!({u})) {{\n        /* Never taken: the rounds end before {rounds} (the gate follows them). */\n        {local} = {};\n    }}\n",
                    r.at_stop.lo
                ),
            ),
            _ => (String::new(), String::new()),
        };
        let n = self
            .helpers
            .borrow()
            .iter()
            .filter(|(n, _)| n.contains("_rounds_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_rounds_{n}", c.prefix),
            format!(
                "\n/* {element}: a value computed in at most {rounds} rounds. */\n/*@ {requires}{from}assigns \\nothing;{ensures} */\nstatic int32_t {{NAME}}({})\n{{\n    int32_t {local} = start;\n    /*@ loop invariant 0 <= round_index <= {rounds};{invariant}\n        loop assigns round_index, {local};\n        loop variant {rounds} - round_index; */\n    for (uint16_t round_index = 0U; round_index < {rounds}U; round_index++) {{\n        if ({u}) {{\n            break;\n        }}\n        {local} = {t};\n    }}\n{after}    return {local};\n}}\n",
                decls.join(", "),
                requires = if fields {
                    "requires \\valid_read(self);\n    "
                } else {
                    ""
                },
            ),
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
    fn accumulate(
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
        let b = self.expr(c, params, element, value, "self->");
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
        let invariant = e.map_or(String::new(), |e| {
            format!(
                "\n        loop invariant position * ({}) <= sum <= position * ({});",
                e.lo.min(0),
                e.hi.max(0)
            )
        });
        let ensures = e.map_or(String::new(), |e| {
            format!(
                "\n    ensures {} <= \\result <= {};",
                n * e.lo.min(0),
                n * e.hi.max(0)
            )
        });
        let requires: String = requires
            .iter()
            .map(|r| format!("requires {r};\n    "))
            .collect();
        let k = self
            .helpers
            .borrow()
            .iter()
            .filter(|(h, _)| h.contains("_sum_of_"))
            .count()
            + 1;
        let name = self.helper(
            &format!("{}_sum_of_{k}", c.prefix),
            format!(
                "\n/* {element}: a sum over {}. */\n/*@ {requires}assigns \\nothing;{ensures} */\nstatic int32_t {{NAME}}({})\n{{\n    int32_t sum = 0;\n    /*@ loop invariant 0 <= position <= {n};{invariant}\n        loop assigns position, sum;\n        loop variant {n} - position; */\n    for ({count_type} position = 0U; (position < self->{}) && (position < {n}U); position++) {{\n        const int32_t {local} = (int32_t)self->{}[position];\n        sum += {b};\n    }}\n    return sum;\n}}\n",
                f.attr.id,
                decls.join(", "),
                f.count(),
                f.ident,
            ),
        );
        let mut call = vec![pointer(obj)];
        call.extend(args);
        Ok((format!("{name}({})", call.join(", ")), CTy::Int, true))
    }
}

/// The fields a value reads, once each.
fn fields_read<'v>(v: &'v Value, out: &mut Vec<&'v str>) {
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
fn reads_field(v: &Value) -> bool {
    matches!(
        v,
        Value::Field { .. }
            | Value::Count { .. }
            | Value::Total { .. }
            | Value::Pick { .. }
            | Value::Item { .. }
    ) || v.children().into_iter().any(reads_field)
}
