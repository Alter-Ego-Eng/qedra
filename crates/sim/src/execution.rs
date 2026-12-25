//! Executing events: procedures, values, conditions and the search for states.

use super::*;

impl<'a> Sim<'a> {
    /// The effects of a transition on a copy of the object.
    /// What a branch of a procedure does: its writes, list updates and
    /// calls, each reading the object as it was before the event.
    pub(super) fn execute(
        &self,
        obj: &Object,
        scope: &Scope,
        b: &Branch,
        results: &mut std::slice::Iter<'_, Option<i64>>,
    ) -> (Outcome, Object) {
        let mut next = obj.clone();
        let mut outcome = Outcome::Ok;
        for w in &b.writes {
            match (
                self.index(&w.attribute),
                self.value(obj, None, scope, &w.value),
            ) {
                (Some(i), Some(v)) => next.values[i] = v,
                _ => outcome = Outcome::RuleBroken,
            }
        }
        next.state = self.state_index(&b.target);
        for u in &b.updates {
            let Some(i) = self.index(&u.list) else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            let cap = self.class.values[i].capacity.unwrap_or(0) as usize;
            if let Val::List(items) = &mut next.values[i] {
                match &u.value {
                    None => items.clear(),
                    Some(x) => match self.value(obj, None, scope, x) {
                        Some(v) if items.len() < cap => items.push(v),
                        _ => outcome = Outcome::RuleBroken,
                    },
                }
            }
        }
        // Stores of unrolled lists (step 21d): positions first, then the
        // count, which keeps the positions below it.
        for s in &b.stores {
            let when = s
                .when
                .as_ref()
                .map_or(Some(Val::Bool(true)), |w| self.value(obj, None, scope, w));
            let (Some(i), Some(when), Some(v)) = (
                self.index(&s.list),
                when,
                self.value(obj, None, scope, &s.value),
            ) else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            if when != Val::Bool(true) {
                continue;
            }
            let Val::List(items) = &mut next.values[i] else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            match (s.position.and_then(|p| usize::try_from(p).ok()), v) {
                (Some(p), v) if p < items.len() => items[p] = v,
                (Some(p), v) if p == items.len() => items.push(v),
                (None, Val::Int(n)) => match usize::try_from(n) {
                    Ok(n) if n <= items.len() => items.truncate(n),
                    _ => outcome = Outcome::RuleBroken,
                },
                _ => outcome = Outcome::RuleBroken,
            }
        }
        for c in &b.calls {
            let (Some(op), Some(i)) = (self.operation(&c.operation), self.index(&c.attribute))
            else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            let args: Option<Scope> = op
                .params
                .iter()
                .zip(&c.arguments)
                .map(|(p, a)| self.value(obj, None, scope, a).map(|v| (p.name.clone(), v)))
                .collect();
            let result = if op.cases.is_empty() {
                match results.next().copied().flatten() {
                    None if op.refuses => Some(None),
                    None => None,
                    Some(v) => {
                        let in_range = op
                            .result
                            .range
                            .as_ref()
                            .is_none_or(|r| r.min <= v && v <= r.max);
                        in_range.then(|| Some(self.result_val(op, v)))
                    }
                }
            } else {
                args.and_then(|args| self.cases(op, &args))
            };
            match result {
                Some(Some(v)) => next.values[i] = v,
                Some(None) => {
                    if outcome == Outcome::Ok {
                        outcome = Outcome::Refused;
                    }
                }
                None => outcome = Outcome::RuleBroken,
            }
        }
        (outcome, next)
    }

    /// Evaluate a value of a procedure on an object; `before`, in a
    /// postcondition, is the object before the event. `None` when it reads
    /// something the interpreter does not have.
    pub(super) fn value(
        &self,
        obj: &Object,
        before: Option<&Object>,
        scope: &Scope,
        v: &Value,
    ) -> Option<Val> {
        let int = |v: Val| match v {
            Val::Int(n) => Some(n),
            _ => None,
        };
        let list = |id: &str| match self.index(id).and_then(|i| obj.values.get(i)) {
            Some(Val::List(items)) => Some(items.clone()),
            _ => None,
        };
        let go = |x: &Value| self.value(obj, before, scope, x);
        Some(match v {
            Value::Truth { value } => Val::Bool(*value),
            Value::Constant { value } => Val::Int(*value),
            Value::Literal { literal } => Val::Enum(self.literal(literal)?),
            Value::Field { attribute } => obj.values.get(self.index(attribute)?)?.clone(),
            Value::Earlier { attribute } => before?.values.get(self.index(attribute)?)?.clone(),
            Value::Name { name } => scope.iter().rev().find(|(n, _)| n == name)?.1.clone(),
            Value::Accumulate {
                variable,
                list: l,
                value,
                ..
            } => {
                let mut inner = scope.clone();
                let mut total = 0i64;
                for item in list(l)? {
                    inner.push((variable.clone(), item));
                    total += int(self.value(obj, before, &inner, value)?)?;
                    inner.pop();
                }
                Val::Int(total)
            }
            // A value computed in rounds: at most `rounds` steps.
            Value::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
                ..
            } => {
                let mut x = go(start)?;
                for _ in 0..*rounds {
                    let mut inner = scope.clone();
                    inner.push((var.clone(), x.clone()));
                    match self.value(obj, before, &inner, stop)? {
                        Val::Bool(true) => break,
                        Val::Bool(false) => x = self.value(obj, before, &inner, step)?,
                        _ => return None,
                    }
                }
                x
            }
            // An operation that calls itself: its body, run on the
            // arguments (its measure decreases, so this ends).
            Value::Apply {
                operation,
                arguments,
            } => {
                let op = self.operation(operation)?;
                let args: Scope = op
                    .params
                    .iter()
                    .zip(arguments)
                    .map(|(p, a)| go(a).map(|v| (p.name.clone(), v)))
                    .collect::<Option<_>>()?;
                self.cases(op, &args)??
            }
            Value::Unary { operator, operand } => match (operator, go(operand)?) {
                (Operator::Not, Val::Bool(b)) => Val::Bool(!b),
                (Operator::Neg, Val::Int(n)) => Val::Int(-n),
                _ => return None,
            },
            Value::Binary {
                operator,
                left,
                right,
            } => {
                let l = go(left)?;
                match (operator, &l) {
                    (Operator::And, Val::Bool(false)) => return Some(Val::Bool(false)),
                    (Operator::Or, Val::Bool(true)) => return Some(Val::Bool(true)),
                    _ => {}
                }
                let r = go(right)?;
                match operator {
                    Operator::Add => Val::Int(int(l)? + int(r)?),
                    Operator::Sub => Val::Int(int(l)? - int(r)?),
                    Operator::Mul => Val::Int(int(l)? * int(r)?),
                    Operator::Eq => Val::Bool(l == r),
                    Operator::Ne => Val::Bool(l != r),
                    Operator::Lt => Val::Bool(int(l)? < int(r)?),
                    Operator::Le => Val::Bool(int(l)? <= int(r)?),
                    Operator::Gt => Val::Bool(int(l)? > int(r)?),
                    Operator::Ge => Val::Bool(int(l)? >= int(r)?),
                    Operator::And | Operator::Or => r,
                    Operator::Not | Operator::Neg => return None,
                }
            }
            Value::Count { list: l } => Val::Int(list(l)?.len() as i64),
            Value::Total { list: l } => {
                Val::Int(list(l)?.into_iter().map(int).sum::<Option<i64>>()?)
            }
            Value::Pick {
                list: l,
                largest,
                empty,
            } => Val::Int(extreme(list(l)?, *largest, *empty)?),
            // None on an empty list, which the gate rules out (R.ListEnd).
            Value::Item { list: l, last } => {
                let items = list(l)?;
                if *last {
                    items.into_iter().last()?
                } else {
                    items.into_iter().next()?
                }
            }
            Value::Exists {
                variable,
                list: l,
                condition,
            }
            | Value::ForAll {
                variable,
                list: l,
                condition,
            } => {
                let exists = matches!(v, Value::Exists { .. });
                let mut inner = scope.clone();
                for item in list(l)? {
                    inner.push((variable.clone(), item));
                    let b = self.value(obj, before, &inner, condition)? == Val::Bool(true);
                    inner.pop();
                    if b == exists {
                        return Some(Val::Bool(exists));
                    }
                }
                Val::Bool(!exists)
            }
            // Unrolled lists (step 21d): a position the list does not
            // hold has no value, so a rewrite that reads one unguarded
            // disagrees with the model.
            Value::Element { list: l, position } => {
                list(l)?.get(usize::try_from(*position).ok()?)?.clone()
            }
            Value::Choice {
                condition,
                chosen,
                other,
            } => match go(condition)? {
                Val::Bool(true) => go(chosen)?,
                Val::Bool(false) => go(other)?,
                _ => return None,
            },
            // Quantifiers and sums as loops (step 21d): the captured names
            // are in scope by name already.
            Value::Loop {
                fold: Fold::Sum,
                list: l,
                ..
            } => Val::Int(list(l)?.into_iter().map(int).sum::<Option<i64>>()?),
            Value::Loop {
                fold: fold @ (Fold::Largest | Fold::Smallest),
                list: l,
                start,
                ..
            } => Val::Int(extreme(list(l)?, *fold == Fold::Largest, (*start)?)?),
            Value::Loop {
                fold,
                variable,
                list: l,
                condition,
                ..
            } => {
                let (variable, condition) = (variable.as_ref()?, condition.as_ref()?);
                let any = *fold == Fold::Any;
                let mut inner = scope.clone();
                for item in list(l)? {
                    inner.push((variable.clone(), item));
                    let b = self.value(obj, before, &inner, condition)? == Val::Bool(true);
                    inner.pop();
                    if b == any {
                        return Some(Val::Bool(any));
                    }
                }
                Val::Bool(!any)
            }
            Value::Fraction { .. }
            | Value::Text { .. }
            | Value::Length { .. }
            | Value::Contains { .. } => return None,
        })
    }

    pub(super) fn run(
        &self,
        obj: &Object,
        scope: &Scope,
        t: &qed_model::ir::Transition,
        results: &mut std::slice::Iter<'_, Option<i64>>,
    ) -> (Outcome, Object) {
        let mut next = obj.clone();
        let mut outcome = Outcome::Ok;
        for a in &t.effect {
            match (self.index(&a.target), self.eval(obj, scope, &a.value)) {
                (Some(i), Some(v)) => next.values[i] = v,
                _ => outcome = Outcome::RuleBroken,
            }
        }
        next.state = self.state_index(&t.target);
        for u in &t.updates {
            let Some(i) = self.index(&u.target) else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            let cap = self.class.values[i].capacity.unwrap_or(0) as usize;
            let value = u.value.as_ref().and_then(|x| self.eval(obj, scope, x));
            if let Val::List(items) = &mut next.values[i] {
                match (u.op.clone(), value) {
                    (ListOp::Clear, _) => items.clear(),
                    (ListOp::Append, Some(v)) if items.len() < cap => items.push(v),
                    _ => outcome = Outcome::RuleBroken,
                }
            }
        }
        for c in &t.calls {
            let (Some(op), Some(i)) = (self.operation(&c.operation), self.index(&c.target)) else {
                outcome = Outcome::RuleBroken;
                continue;
            };
            let args: Option<Scope> = op
                .params
                .iter()
                .zip(&c.args)
                .map(|(p, a)| self.eval(obj, scope, a).map(|v| (p.name.clone(), v)))
                .collect();
            let result = if op.cases.is_empty() {
                // The integrator's function: its result is the test's; one
                // outside its range breaks the contract.
                match results.next().copied().flatten() {
                    None if op.refuses => Some(None),
                    None => None,
                    Some(v) => {
                        let in_range = op
                            .result
                            .range
                            .as_ref()
                            .is_none_or(|r| r.min <= v && v <= r.max);
                        in_range.then(|| Some(self.result_val(op, v)))
                    }
                }
            } else {
                args.and_then(|args| self.cases(op, &args))
            };
            match result {
                Some(Some(v)) => next.values[i] = v,
                Some(None) => {
                    if outcome == Outcome::Ok {
                        outcome = Outcome::Refused;
                    }
                }
                None => outcome = Outcome::RuleBroken,
            }
        }
        (outcome, next)
    }

    /// A library operation's result: the first case whose condition holds;
    /// `Some(None)` when it refuses.
    pub(super) fn cases(&self, op: &Operation, args: &Scope) -> Option<Option<Val>> {
        let none = Object {
            state: 0,
            values: Vec::new(),
        };
        self.cases_on(&none, op, args)
    }

    /// The cases of an operation on an object: an operation of a class
    /// reads the object's values.
    pub(super) fn cases_on(
        &self,
        obj: &Object,
        op: &Operation,
        args: &Scope,
    ) -> Option<Option<Val>> {
        for case in &op.cases {
            let holds = match &case.condition {
                Some(g) => self.eval(obj, args, g)? == Val::Bool(true),
                None => true,
            };
            if holds {
                return Some(match &case.result {
                    Some(r) => Some(self.eval(obj, args, r)?),
                    None => None,
                });
            }
        }
        Some(None)
    }

    pub(super) fn result_val(&self, op: &Operation, v: i64) -> Val {
        match &op.result.r#type {
            TypeRef::PrimTypeRef {
                prim: PrimType::Bool,
            } => Val::Bool(v != 0),
            TypeRef::EnumTypeRef { .. } => Val::Enum(v as usize),
            _ => Val::Int(v),
        }
    }

    pub(super) fn index(&self, attr: &str) -> Option<usize> {
        self.class.values.iter().position(|v| v.attr.id == attr)
    }

    /// Whether every range, list capacity and rule holds.
    pub fn rules_hold(&self, obj: &Object) -> bool {
        for (v, val) in self.class.values.iter().zip(&obj.values) {
            let r = bounded::range(&v.kind);
            let in_range = |x: &Val| match (x, r) {
                (Val::Int(n), Some(r)) => r.min <= *n && *n <= r.max,
                _ => true,
            };
            match val {
                Val::List(items) => {
                    if items.len() as i64 > v.capacity.unwrap_or(0) || !items.iter().all(in_range) {
                        return false;
                    }
                }
                x if !in_range(x) => return false,
                _ => {}
            }
        }
        self.class
            .class
            .invariants
            .iter()
            .all(|inv| self.eval(obj, &Vec::new(), &inv.expr) == Some(Val::Bool(true)))
    }

    /// Evaluate an expression; `None` when it reads something the
    /// interpreter does not have.
    pub(super) fn eval(&self, obj: &Object, scope: &Scope, e: &Expr) -> Option<Val> {
        let int = |v: Val| match v {
            Val::Int(n) => Some(n),
            _ => None,
        };
        let list = |id: &str| match self.index(id).and_then(|i| obj.values.get(i)) {
            Some(Val::List(items)) => Some(items.clone()),
            _ => None,
        };
        Some(match e {
            Expr::BoolLit { value } => Val::Bool(*value),
            Expr::IntLit { value } => Val::Int(*value),
            Expr::EnumLit { literal } => Val::Enum(self.literal(literal)?),
            Expr::AttrRef { attr } => obj.values.get(self.index(attr)?)?.clone(),
            Expr::ParamRef { name } => scope.iter().rev().find(|(n, _)| n == name)?.1.clone(),
            // In a postcondition: the value bound by `post_holds`.
            Expr::Before { attr } => {
                let key = format!("@pre {attr}");
                scope.iter().rev().find(|(n, _)| *n == key)?.1.clone()
            }
            Expr::Unary { op, operand } => {
                let v = self.eval(obj, scope, operand)?;
                match (op, v) {
                    (UnaryOp::Not, Val::Bool(b)) => Val::Bool(!b),
                    (UnaryOp::Neg, Val::Int(n)) => Val::Int(-n),
                    _ => return None,
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let l = self.eval(obj, scope, lhs)?;
                // `and` and `or` read their right side only when needed,
                // as C's `&&` and `||` do.
                match (op, &l) {
                    (BinaryOp::And, Val::Bool(false)) => return Some(Val::Bool(false)),
                    (BinaryOp::Or, Val::Bool(true)) => return Some(Val::Bool(true)),
                    _ => {}
                }
                let r = self.eval(obj, scope, rhs)?;
                match op {
                    BinaryOp::Add => Val::Int(int(l)? + int(r)?),
                    BinaryOp::Sub => Val::Int(int(l)? - int(r)?),
                    BinaryOp::Mul => Val::Int(int(l)? * int(r)?),
                    BinaryOp::Eq => Val::Bool(l == r),
                    BinaryOp::Ne => Val::Bool(l != r),
                    BinaryOp::Lt => Val::Bool(int(l)? < int(r)?),
                    BinaryOp::Le => Val::Bool(int(l)? <= int(r)?),
                    BinaryOp::Gt => Val::Bool(int(l)? > int(r)?),
                    BinaryOp::Ge => Val::Bool(int(l)? >= int(r)?),
                    BinaryOp::And | BinaryOp::Or => r,
                    // A whole power of an integer; a quotient alone is a
                    // decimal, which the interpreter does not hold.
                    BinaryOp::Pow => Val::Int(int(l)?.checked_pow(u32::try_from(int(r)?).ok()?)?),
                    BinaryOp::Div => return None,
                    // The interpreter holds no times (fixed-size targets,
                    // whose models it runs, refuse them).
                    BinaryOp::Earlier | BinaryOp::Later => return None,
                }
            }
            Expr::Convert { value, factor, .. } => {
                Val::Int(int(self.eval(obj, scope, value)?)? * factor)
            }
            // A formula (step 57), read on integers: a quotient only when
            // rounded down or up, exactly; what needs decimals reads as
            // nothing.
            Expr::Formula { body } => self.eval(obj, scope, body)?,
            Expr::Apply {
                function,
                argument,
                others,
            } => {
                use qed_model::ir::Function as F;
                let args: Vec<&Expr> = std::iter::once(argument.as_ref()).chain(others).collect();
                let quotient = |e: &Expr| match e {
                    Expr::Binary {
                        op: BinaryOp::Div,
                        lhs,
                        rhs,
                    } => {
                        let a = int(self.eval(obj, scope, lhs)?)?;
                        let b = int(self.eval(obj, scope, rhs)?)?;
                        (b != 0).then(|| floor_div(a, b))
                    }
                    other => int(self.eval(obj, scope, other)?),
                };
                let ints = || -> Option<Vec<i64>> {
                    args.iter()
                        .map(|a| int(self.eval(obj, scope, a)?))
                        .collect()
                };
                // The floor or ceiling of `x` by a whole number, as the
                // gate reads `⌊x / k⌋` (`qed_model::formulas`).
                if let ([d], F::Floor | F::Ceiling) = (others.as_slice(), function) {
                    let a = int(self.eval(obj, scope, argument)?)?;
                    let b = int(self.eval(obj, scope, d)?)?;
                    if b == 0 {
                        return None;
                    }
                    return Some(Val::Int(if *function == F::Floor {
                        floor_div(a, b)
                    } else {
                        -floor_div(-a, b)
                    }));
                }
                match function {
                    F::Floor => Val::Int(quotient(argument)?),
                    F::Ceiling => Val::Int(match argument.as_ref() {
                        Expr::Binary {
                            op: BinaryOp::Div,
                            lhs,
                            rhs,
                        } => {
                            let a = int(self.eval(obj, scope, lhs)?)?;
                            let b = int(self.eval(obj, scope, rhs)?)?;
                            if b == 0 {
                                return None;
                            }
                            -floor_div(-a, b)
                        }
                        other => int(self.eval(obj, scope, other)?)?,
                    }),
                    F::Abs => Val::Int(ints()?.first()?.checked_abs()?),
                    F::Min => Val::Int(ints()?.into_iter().min()?),
                    F::Max => Val::Int(ints()?.into_iter().max()?),
                    F::Sqrt | F::Exp | F::Ln | F::Sin | F::Cos | F::Tan => return None,
                }
            }
            Expr::Count { list: l } => Val::Int(list(l)?.len() as i64),
            Expr::Sum { list: l } => Val::Int(list(l)?.into_iter().map(int).sum::<Option<i64>>()?),
            Expr::Extreme {
                list: l,
                extremum,
                empty,
            } => Val::Int(extreme(
                list(l)?,
                *extremum == qed_model::ir::Extremum::Largest,
                *empty,
            )?),
            // None on an empty list, which the gate rules out (step 27).
            Expr::EndOf { list: l, which } => {
                let items = list(l)?;
                match which {
                    qed_model::ir::ListEnd::First => items.into_iter().next()?,
                    qed_model::ir::ListEnd::Last => items.into_iter().last()?,
                }
            }
            Expr::Accumulate {
                var,
                list: l,
                value,
            } => {
                let mut inner = scope.clone();
                let mut total = 0i64;
                for item in list(l)? {
                    inner.push((var.clone(), item));
                    total += int(self.eval(obj, &inner, value)?)?;
                    inner.pop();
                }
                Val::Int(total)
            }
            Expr::Exists { var, list: l, body } | Expr::ForAll { var, list: l, body } => {
                let exists = matches!(e, Expr::Exists { .. });
                let mut inner = scope.clone();
                for item in list(l)? {
                    inner.push((var.clone(), item));
                    let b = self.eval(obj, &inner, body)? == Val::Bool(true);
                    inner.pop();
                    if b == exists {
                        return Some(Val::Bool(exists));
                    }
                }
                Val::Bool(!exists)
            }
            // Only the branch taken is read, as C's `?:` does.
            Expr::Choice {
                condition,
                chosen,
                other,
            } => match self.eval(obj, scope, condition)? {
                Val::Bool(true) => self.eval(obj, scope, chosen)?,
                Val::Bool(false) => self.eval(obj, scope, other)?,
                _ => return None,
            },
            Expr::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
            } => {
                let mut x = self.eval(obj, scope, start)?;
                for _ in 0..*rounds {
                    let mut inner = scope.clone();
                    inner.push((var.clone(), x.clone()));
                    match self.eval(obj, &inner, stop)? {
                        Val::Bool(true) => break,
                        Val::Bool(false) => x = self.eval(obj, &inner, step)?,
                        _ => return None,
                    }
                }
                x
            }
            // Calls left after expansion: of an operation that calls itself.
            Expr::Invoke { operation, args } => {
                let op = self.operation(operation)?;
                let args: Scope = op
                    .params
                    .iter()
                    .zip(args)
                    .map(|(p, a)| self.eval(obj, scope, a).map(|v| (p.name.clone(), v)))
                    .collect::<Option<_>>()?;
                self.cases_on(obj, op, &args)??
            }
            // The harness expands derived values before simulating.
            // Fixed-size objects hold no other objects.
            Expr::DerivedRef { .. }
            | Expr::Member { .. }
            | Expr::Presence { .. }
            | Expr::ElementsOf { .. }
            | Expr::Parts { .. }
            | Expr::Reachable { .. }
            | Expr::TextTest { .. }
            | Expr::KindTest { .. }
            | Expr::Distinct { .. }
            | Expr::AllDistinct { .. }
            | Expr::Consecutive { .. }
            | Expr::EachWord { .. }
            | Expr::OneOf { .. }
            | Expr::PowerOfTwo { .. }
            | Expr::Linked { .. }
            | Expr::LinkedFrom { .. }
            | Expr::LinkedCount { .. }
            | Expr::LinkedEach { .. }
            | Expr::LinkedSum { .. }
            | Expr::DecimalLit { .. }
            | Expr::StringLit { .. }
            | Expr::Length { .. }
            | Expr::Contains { .. }
            | Expr::Concat { .. }
            | Expr::Slice { .. }
            | Expr::Lowercase { .. }
            | Expr::Spell { .. } => return None,
        })
    }

    /// How far an expression is from holding (0 when it holds): the branch
    /// distance of search-based testing, on whole numbers.
    pub(super) fn distance(&self, obj: &Object, scope: &Scope, e: &Expr) -> i64 {
        const FAR: i64 = 1 << 20;
        let int = |x: &Expr| match self.eval(obj, scope, x) {
            Some(Val::Int(n)) => Some(n),
            _ => None,
        };
        match e {
            Expr::Binary { op, lhs, rhs } => match op {
                BinaryOp::And => self
                    .distance(obj, scope, lhs)
                    .saturating_add(self.distance(obj, scope, rhs)),
                BinaryOp::Or => self
                    .distance(obj, scope, lhs)
                    .min(self.distance(obj, scope, rhs)),
                BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Eq => {
                    let (Some(a), Some(b)) = (int(lhs), int(rhs)) else {
                        return if self.eval(obj, scope, e) == Some(Val::Bool(true)) {
                            0
                        } else {
                            FAR
                        };
                    };
                    match op {
                        BinaryOp::Lt => (a - b + 1).max(0),
                        BinaryOp::Le => (a - b).max(0),
                        BinaryOp::Gt => (b - a + 1).max(0),
                        BinaryOp::Ge => (b - a).max(0),
                        _ => (a - b).abs(),
                    }
                }
                _ => i64::from(self.eval(obj, scope, e) != Some(Val::Bool(true))),
            },
            _ => i64::from(self.eval(obj, scope, e) != Some(Val::Bool(true))),
        }
    }

    /// How far an object is from firing a transition with some step: the
    /// distance of its condition, then whether the state differs.
    pub(super) fn reach(
        &self,
        obj: &Object,
        t: &qed_model::ir::Transition,
        steps: &[Step],
    ) -> (i64, bool) {
        let event = self
            .class
            .events
            .iter()
            .position(|e| e.transitions.iter().any(|u| u.id == t.id));
        let d = match (&t.guard, event) {
            (None, _) => 0,
            (Some(g), Some(i)) => steps
                .iter()
                .filter(|s| s.event == i)
                .map(|s| {
                    let e = &self.class.events[i];
                    let scope: Scope = e
                        .params
                        .iter()
                        .zip(e.kinds.iter().zip(&s.args))
                        .map(|(p, (k, a))| (p.name.clone(), arg(k, *a)))
                        .collect();
                    self.distance(obj, &scope, g)
                })
                .min()
                .unwrap_or(0),
            (Some(_), None) => 0,
        };
        (d, self.state_index(&t.source) != obj.state)
    }
}

/// The largest integer at most `a / b` (`b` not 0).
fn floor_div(a: i64, b: i64) -> i64 {
    let q = a / b;
    if a % b != 0 && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}
