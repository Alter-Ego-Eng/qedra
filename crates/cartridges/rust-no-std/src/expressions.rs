//! Rust expressions from model values.

use super::*;

/// The longest conditional value written in place; longer ones are
/// functions of their own.
const CHOICE_WIDTH: usize = 60;

impl<'a> Core<'a> {
    /// An expression in `i32` arithmetic: its text, type and precedence.
    pub(super) fn expr(
        &self,
        c: &BoundedClass<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        x: &Value,
        obj: &str,
    ) -> Result<(String, Ty, u8), CartridgeError> {
        let wrap = |r: &(String, Ty, u8), min: u8| {
            if r.2 >= min {
                r.0.clone()
            } else {
                format!("({})", r.0)
            }
        };
        Ok(match x {
            Value::Constant { value } if *value < 0 => (int(*value), Ty::Int, UNARY),
            Value::Constant { value } => (int(*value), Ty::Int, ATOM),
            Value::Truth { value } => (value.to_string(), Ty::Bool, ATOM),
            Value::Literal { literal } => {
                let l = self
                    .enum_literal(literal)
                    .ok_or_else(|| unsupported(element, format!("unknown value {literal}")))?;
                let owner = literal.rsplit_once('.').map_or("", |p| p.0).to_string();
                (l, Ty::Enum(owner), ATOM)
            }
            Value::Field { attribute: attr } => {
                let v = c
                    .values
                    .iter()
                    .find(|v| v.attr.id == *attr)
                    .ok_or_else(|| unsupported(element, format!("{attr} is not stored")))?;
                match &v.kind {
                    Kind::IntKind { .. } => (local(&v.attr.name), Ty::Int, ATOM),
                    k => (
                        format!("{obj}.{}", ident(&snake(&v.attr.name))),
                        ty(k),
                        ATOM,
                    ),
                }
            }
            Value::Earlier { .. } => {
                return Err(unsupported(
                    element,
                    "a value before the event is read only in a postcondition",
                ));
            }
            Value::Name { name } if self.scope.borrow().iter().any(|(v, _)| v == name) => {
                let scope = self.scope.borrow();
                let (_, t) = scope.iter().rev().find(|(v, _)| v == name).unwrap();
                (local(name), t.clone(), ATOM)
            }
            Value::Name { name } => {
                let e = e.ok_or_else(|| unsupported(element, "a parameter outside an event"))?;
                let i = e
                    .params
                    .iter()
                    .position(|p| p.name == *name)
                    .ok_or_else(|| unsupported(element, format!("unknown parameter {name}")))?;
                (local(name), ty(&e.kinds[i]), ATOM)
            }
            Value::Unary {
                operator: op,
                operand,
            } => {
                let r = self.expr(c, e, element, operand, obj)?;
                match op {
                    Operator::Not => (format!("!{}", wrap(&r, UNARY)), Ty::Bool, UNARY),
                    Operator::Neg => (format!("-{}", wrap(&r, UNARY)), r.1, UNARY),
                    _ => return Err(unsupported(element, format!("{op:?} on one value"))),
                }
            }
            // `x + 0`, `x - 0`, `x * 1`, left by expanding a call: `x`.
            Value::Binary {
                operator: Operator::Add | Operator::Sub,
                left: lhs,
                right: rhs,
            } if matches!(rhs.as_ref(), Value::Constant { value: 0 }) => {
                return self.expr(c, e, element, lhs, obj);
            }
            Value::Binary {
                operator: Operator::Mul,
                left: lhs,
                right: rhs,
            } if matches!(rhs.as_ref(), Value::Constant { value: 1 }) => {
                return self.expr(c, e, element, lhs, obj);
            }
            // `x == true` is `x`, `x == false` is `!x` (as clippy asks).
            Value::Binary {
                operator: op @ (Operator::Eq | Operator::Ne),
                left: lhs,
                right: rhs,
            } if matches!(rhs.as_ref(), Value::Truth { .. })
                && self.expr(c, e, element, lhs, obj)?.1 == Ty::Bool =>
            {
                let Value::Truth { value } = rhs.as_ref() else {
                    unreachable!()
                };
                let l = self.expr(c, e, element, lhs, obj)?;
                if *value == matches!(op, Operator::Eq) {
                    l
                } else {
                    (format!("!{}", wrap(&l, UNARY)), Ty::Bool, UNARY)
                }
            }
            Value::Binary {
                operator: op,
                left: lhs,
                right: rhs,
            } if range_test(op, lhs, rhs).is_some() => {
                // As clippy asks: `x < 50 || x > 4000` is `!(50..=4000).contains(&x)`.
                let (inside, v, lo, hi) = range_test(op, lhs, rhs).expect("a range test");
                let x = self.expr(c, e, element, v, obj)?;
                let test = format!("({}..={}).contains(&{})", int(lo), int(hi), wrap(&x, UNARY));
                if inside {
                    (test, Ty::Bool, ATOM)
                } else {
                    (format!("!{test}"), Ty::Bool, UNARY)
                }
            }
            Value::Binary {
                operator: op,
                left: lhs,
                right: rhs,
            } => {
                let l = self.expr(c, e, element, lhs, obj)?;
                let r = self.expr(c, e, element, rhs, obj)?;
                let (sym, t, p) = match op {
                    Operator::Add => ("+", Ty::Int, ADD),
                    Operator::Sub => ("-", Ty::Int, ADD),
                    Operator::Mul => ("*", Ty::Int, MUL),
                    Operator::Eq => ("==", Ty::Bool, CMP),
                    Operator::Ne => ("!=", Ty::Bool, CMP),
                    Operator::Lt => ("<", Ty::Bool, CMP),
                    Operator::Le => ("<=", Ty::Bool, CMP),
                    Operator::Gt => (">", Ty::Bool, CMP),
                    Operator::Ge => (">=", Ty::Bool, CMP),
                    Operator::And => ("&&", Ty::Bool, AND),
                    Operator::Or => ("||", Ty::Bool, OR),
                    Operator::Not | Operator::Neg => {
                        return Err(unsupported(element, format!("{op:?} on two values")));
                    }
                };
                // Comparisons do not chain; the right operand of `-` binds tighter.
                let lmin = if p == CMP { p + 1 } else { p };
                (
                    format!("{} {sym} {}", wrap(&l, lmin), wrap(&r, p + 1)),
                    t,
                    p,
                )
            }
            Value::Count { list } | Value::Total { list } => {
                let v = self.list(c, element, list)?;
                let op = if matches!(x, Value::Count { .. }) {
                    "count"
                } else {
                    "sum"
                };
                (
                    format!("{obj}.{}.{op}()", ident(&snake(&v.attr.name))),
                    Ty::Int,
                    ATOM,
                )
            }
            // The first or last value, which the gate proved exists (rule
            // R.ListEnd); the method still gives the range's lowest value
            // for an empty list, so that it never panics.
            Value::Item { list, last } => {
                let v = self.list(c, element, list)?;
                let Kind::IntKind { range } = &v.kind else {
                    return Err(unsupported(
                        element,
                        "the first or last value of a list that is not of integers",
                    ));
                };
                let op = if *last { "last" } else { "first" };
                (
                    format!(
                        "{obj}.{}.{op}({})",
                        ident(&snake(&v.attr.name)),
                        int(range.min)
                    ),
                    Ty::Int,
                    ATOM,
                )
            }
            Value::Pick {
                list,
                largest,
                empty,
            } => {
                let v = self.list(c, element, list)?;
                let op = if *largest { "largest" } else { "smallest" };
                (
                    format!(
                        "{obj}.{}.{op}({})",
                        ident(&snake(&v.attr.name)),
                        int(*empty)
                    ),
                    Ty::Int,
                    ATOM,
                )
            }
            Value::Exists {
                variable: var,
                list,
                condition: body,
            }
            | Value::ForAll {
                variable: var,
                list,
                condition: body,
            } => {
                let v = self.list(c, element, list)?;
                let elements = if matches!(v.kind, Kind::IntKind { .. }) {
                    "ints"
                } else {
                    "items"
                };
                self.scope.borrow_mut().push((var.clone(), ty(&v.kind)));
                let b = self.expr(c, e, element, body, obj);
                self.scope.borrow_mut().pop();
                let b = b?;
                let quantifier = if matches!(x, Value::Exists { .. }) {
                    "any"
                } else {
                    "all"
                };
                // Plain loops on the list (no iterator adapters to
                // instantiate per condition): `any_int` for integers.
                let suffix = if elements == "ints" { "_int" } else { "" };
                // An element the condition does not read is `_`.
                let element = if procedure::uses_name(body, var) {
                    local(var)
                } else {
                    "_".to_string()
                };
                (
                    format!(
                        "{obj}.{}.{quantifier}{suffix}(|{element}| {})",
                        ident(&snake(&v.attr.name)),
                        b.0
                    ),
                    Ty::Bool,
                    ATOM,
                )
            }
            Value::Length { .. } | Value::Contains { .. } => {
                return Err(unsupported(
                    element,
                    "text is not supported on no_std targets",
                ));
            }
            Value::Choice {
                condition,
                chosen,
                other,
            } => {
                // Helpers made for the parts, dropped if the whole is one.
                let mark = self.helpers.borrow().len();
                let k = self.expr(c, e, element, condition, obj)?;
                let a = self.expr(c, e, element, chosen, obj)?;
                let b = self.expr(c, e, element, other, obj)?;
                if a.1 != b.1 {
                    return Err(unsupported(element, "a choice between values of two types"));
                }
                // An `if` expression binds loosest: in parentheses as an operand.
                idiom(element, Idiom::Selections)?;
                let text = format!(
                    "core::hint::select_unpredictable({}, {}, {})",
                    k.0, a.0, b.0
                );
                // A long choice (expanded calls nest them) is a function of
                // its own, whose layout rustfmt keeps.
                if text.len() > CHOICE_WIDTH && a.1 == Ty::Int {
                    let made = self.helpers.borrow_mut().split_off(mark);
                    if let Some(call) = self.choice(c, e, element, x, obj)? {
                        return Ok((call, Ty::Int, ATOM));
                    }
                    self.helpers.borrow_mut().extend(made);
                }
                (text, a.1, ATOM)
            }
            // `bounded::recursion` refuses operations that call themselves
            // before anything is lowered.
            // A sum over a list of integers: a function with one loop.
            Value::Accumulate {
                variable: var,
                list,
                value,
                ..
            } => self.accumulate(c, e, element, obj, (var, list, value))?,
            // A value computed in rounds: a function with a bounded loop.
            Value::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
                ..
            } => self.rounds(c, e, element, obj, (var, start, step, stop, *rounds))?,
            Value::Apply { operation, .. } => {
                return Err(unsupported(
                    element,
                    format!("{operation} calls itself, which no_std targets refuse"),
                ));
            }
            Value::Element { .. } | Value::Loop { .. } => {
                return Err(unsupported(
                    element,
                    "no_std targets read lists with iterators: they are not unrolled or written as loops",
                ));
            }
            Value::Fraction { .. } | Value::Text { .. } => {
                return Err(unsupported(
                    element,
                    "decimals and text are not supported on no_std targets",
                ));
            }
        })
    }

    /// A value computed in rounds: a function with one bounded loop, called
    /// with the integers and truths its step and condition read, then the
    /// start. Its body is written where it is called, so it names them as
    /// they are named there.
    fn rounds(
        &self,
        c: &BoundedClass<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        obj: &str,
        (var, start, step, stop, rounds): (&String, &Value, &Value, &Value, i64),
    ) -> Result<(String, Ty, u8), CartridgeError> {
        let s = self.expr(c, e, element, start, obj)?;
        let leaves = self.leaves(c, e, element, obj, &[step, stop], var)?;
        self.scope.borrow_mut().push((var.clone(), Ty::Int));
        let t = self.expr(c, e, element, step, obj);
        let u = self.expr(c, e, element, stop, obj);
        self.scope.borrow_mut().pop();
        let (mut t, mut u) = (t?, u?);
        let x = local(var);
        let mut taken = vec![t.0.as_str(), u.0.as_str(), x.as_str()];
        let names: Vec<&str> = leaves.iter().map(|(n, _)| n.as_str()).collect();
        taken.extend(&names);
        let start = fresh("start", &taken);
        let this = fresh("this", &taken);
        let mut params: Vec<String> = Vec::new();
        let mut args: Vec<String> = Vec::new();
        // The object, when the step or the stop reads a list of it.
        if reads(&t.0, obj) || reads(&u.0, obj) {
            t.0 = rebind(&t.0, obj, &this);
            u.0 = rebind(&u.0, obj, &this);
            params.push(format!("{this}: &{}", pascal(&c.class.name)));
            args.push(obj.to_string());
        }
        params.extend(
            leaves
                .iter()
                .map(|(n, t)| format!("{n}: {}", if *t == Ty::Int { "i32" } else { "bool" })),
        );
        params.push(format!("{start}: i32"));
        let parts = and_parts(&u.0).into_iter().map(str::to_string).collect();
        let mut each = chain(vec![(parts, vec![line("break;")])], None);
        each.push(line(format!("let next = {};", t.0)));
        each.push(line(format!("{x} = next;")));
        let body = function(
            Some(format!("A value computed in at most {rounds} rounds.")),
            &[],
            "fn {NAME}",
            params,
            Some("i32".into()),
            vec![
                line(format!("let mut {x} = {start};")),
                Statement::Loop {
                    head: format!("_ in 0..{rounds}"),
                    body: each,
                },
                line(x),
            ],
        );
        let name = self.helper("rounds", body);
        args.extend(leaves.into_iter().map(|(n, _)| n));
        args.push(s.0);
        Ok((format!("{name}({})", args.join(", ")), Ty::Int, ATOM))
    }

    /// A function of the crate, once: `item` is named `fn {NAME}`; the
    /// name to call is returned (`rounds_1`, `sum_2`).
    fn helper(&self, kind: &str, item: Item) -> String {
        let named = |n: &str| {
            let mut item = item.clone();
            if let Item::Function { head, .. } = &mut item {
                *head = head.replace("{NAME}", n);
            }
            item
        };
        let mut helpers = self.helpers.borrow_mut();
        if let Some((n, _)) = helpers.iter().find(|(n, t)| *t == named(n)) {
            return n.clone();
        }
        let n = format!(
            "{kind}_{}",
            helpers.iter().filter(|(n, _)| n.starts_with(kind)).count() + 1
        );
        helpers.push((n.clone(), named(&n)));
        n
    }

    /// An integer chosen by conditions, as a function with an `if` chain
    /// called with the integers and truths it reads; none when it reads
    /// anything else (lists, other objects).
    fn choice(
        &self,
        c: &BoundedClass<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        x: &Value,
        obj: &str,
    ) -> Result<Option<String>, CartridgeError> {
        fn plain(v: &Value) -> bool {
            matches!(
                v,
                Value::Name { .. }
                    | Value::Field { .. }
                    | Value::Constant { .. }
                    | Value::Truth { .. }
                    | Value::Unary { .. }
                    | Value::Binary { .. }
                    | Value::Choice { .. }
                    | Value::Count { .. }
                    | Value::Item { .. }
            ) && v.children().into_iter().all(plain)
        }
        if !plain(x) {
            return Ok(None);
        }
        let Ok(mut leaves) = self.leaves(c, e, element, obj, &[x], "") else {
            return Ok(None);
        };
        // The lists the choice reads (`the number of`, `the first of`):
        // arguments of the function, passed by reference.
        let mut lists: Vec<(String, String)> = Vec::new();
        let mut pending = vec![x];
        while let Some(v) = pending.pop() {
            let (Value::Count { list } | Value::Item { list, .. }) = v else {
                pending.extend(v.children());
                continue;
            };
            let l = self.list(c, element, list)?;
            let field = ident(&snake(&l.attr.name));
            if !lists.iter().any(|(f, _)| *f == field) {
                lists.push((field, value_type(self.model, l)));
            }
        }
        // The lists are read through the arguments.
        let local_lists = |text: String| {
            lists.iter().fold(text, |t, (field, _)| {
                t.replace(&format!("{obj}.{field}."), &format!("{field}."))
            })
        };
        let mut branches = Vec::new();
        let mut v = x;
        while let Value::Choice {
            condition,
            chosen,
            other,
        } = v
        {
            let k = local_lists(self.expr(c, e, element, condition, obj)?.0);
            let a = local_lists(self.expr(c, e, element, chosen, obj)?.0);
            branches.push((vec![k], vec![line(a)]));
            v = other;
        }
        let b = local_lists(self.expr(c, e, element, v, obj)?.0);
        let body = chain(branches, Some(vec![line(b)]));
        // Each argument: its parameter, then what the call passes; the
        // lists first.
        let mut args: Vec<(String, String)> = lists
            .iter()
            .map(|(f, t)| (format!("{f}: &{t}"), format!("&{obj}.{f}")))
            .collect();
        args.extend(leaves.drain(..).map(|(n, t)| {
            (
                format!("{n}: {}", if t == Ty::Int { "i32" } else { "bool" }),
                n,
            )
        }));
        let params: Vec<String> = args.iter().map(|(p, _)| p.clone()).collect();
        let text = function(
            Some("A value chosen by conditions.".into()),
            &[],
            "fn {NAME}",
            params,
            Some("i32".into()),
            body,
        );
        let name = self.helper("choice", text);
        let args: Vec<String> = args.into_iter().map(|(_, a)| a).collect();
        Ok(Some(format!("{name}({})", args.join(", "))))
    }

    /// A sum over a list of integers: a function with one loop over the
    /// list, called with the list and the integers and truths the value
    /// reads.
    fn accumulate(
        &self,
        c: &BoundedClass<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        obj: &str,
        (var, list, value): (&String, &String, &Value),
    ) -> Result<(String, Ty, u8), CartridgeError> {
        let v = self.list(c, element, list)?;
        if !matches!(v.kind, Kind::IntKind { .. }) {
            return Err(unsupported(element, "a sum over a list of integers"));
        }
        let leaves = self.leaves(c, e, element, obj, &[value], var)?;
        self.scope.borrow_mut().push((var.clone(), Ty::Int));
        let b = self.expr(c, e, element, value, obj);
        self.scope.borrow_mut().pop();
        let mut b = b?;
        let x = local(var);
        let mut taken = vec![b.0.as_str(), x.as_str()];
        let names: Vec<&str> = leaves.iter().map(|(n, _)| n.as_str()).collect();
        taken.extend(&names);
        let (values, value_name) = (fresh("values", &taken), fresh("value", &taken));
        let (total, this) = (fresh("total", &taken), fresh("this", &taken));
        let mut params = vec![format!("{values}: &{}", value_type(self.model, v))];
        let mut args = vec![format!("&{obj}.{}", ident(&snake(&v.attr.name)))];
        // The object, when the value reads a list of it.
        if reads(&b.0, obj) {
            b.0 = rebind(&b.0, obj, &this);
            params.push(format!("{this}: &{}", pascal(&c.class.name)));
            args.push(obj.to_string());
        }
        params.extend(
            leaves
                .iter()
                .map(|(n, t)| format!("{n}: {}", if *t == Ty::Int { "i32" } else { "bool" })),
        );
        let body = function(
            Some("A sum over a list, which the gate proved fits.".into()),
            &[],
            "fn {NAME}",
            params,
            Some("i32".into()),
            vec![
                line(format!("let mut {total} = 0;")),
                // The element only if the value reads it.
                if procedure::uses_name(value, var) {
                    Statement::Loop {
                        head: format!("&{value_name} in {values}.as_slice()"),
                        body: vec![
                            line(format!("let {x} = i32::from({value_name});")),
                            line(format!("{total} += {};", b.0)),
                        ],
                    }
                } else {
                    Statement::Loop {
                        head: format!("_ in {values}.as_slice()"),
                        body: vec![line(format!("{total} += {};", b.0))],
                    }
                },
                line(total.clone()),
            ],
        );
        let name = self.helper("sum", body);
        args.extend(leaves.into_iter().map(|(n, _)| n));
        Ok((format!("{name}({})", args.join(", ")), Ty::Int, ATOM))
    }

    /// The integers and truths values read, besides `var`, as named where
    /// they are read: the arguments of a function the values move into.
    fn leaves(
        &self,
        c: &BoundedClass<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        obj: &str,
        values: &[&Value],
        var: &str,
    ) -> Result<Vec<(String, Ty)>, CartridgeError> {
        // Names a sum or rounds inside binds are theirs, not arguments.
        let mut free: Vec<&str> = Vec::new();
        for v in values {
            procedure::free_names(v, &mut |n| free.push(n));
        }
        let mut leaves: Vec<(String, Ty)> = Vec::new();
        let mut pending: Vec<&Value> = values.to_vec();
        while let Some(v) = pending.pop() {
            let leaf = match v {
                Value::Name { name } => name != var && free.contains(&name.as_str()),
                Value::Field { .. } => true,
                _ => {
                    pending.extend(v.children());
                    false
                }
            };
            if leaf {
                let (text, t, _) = self.expr(c, e, element, v, obj)?;
                if !text
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    || !matches!(t, Ty::Int | Ty::Bool)
                {
                    return Err(unsupported(
                        element,
                        "a value computed in rounds reads only integers and truths on no_std targets",
                    ));
                }
                if !leaves.iter().any(|(n, _)| *n == text) {
                    leaves.push((text, t));
                }
            }
        }
        leaves.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(leaves)
    }
}

/// `base`, or `base_1`, `base_2`, … if code already names it: a name a
/// helper function declares that cannot hide one of the model's.
fn fresh(base: &str, code: &[&str]) -> String {
    let used = |n: &str| {
        code.iter().any(|t| {
            t.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .any(|w| w == n)
        })
    };
    if !used(base) {
        return base.to_string();
    }
    (1..)
        .map(|i| format!("{base}_{i}"))
        .find(|n| !used(n))
        .expect("a free name")
}

/// Whether code reads the object `obj` (`self.cells`).
fn reads(code: &str, obj: &str) -> bool {
    !obj.is_empty()
        && code
            .match_indices(&format!("{obj}."))
            .any(|(i, _)| starts_word(code, i))
}

/// The code with the object `obj` read as `this` instead.
fn rebind(code: &str, obj: &str, this: &str) -> String {
    let from = format!("{obj}.");
    let mut out = String::new();
    let mut rest = 0;
    for (i, _) in code.match_indices(&from) {
        if starts_word(code, i) {
            out.push_str(&code[rest..i]);
            out.push_str(this);
            out.push('.');
            rest = i + from.len();
        }
    }
    out.push_str(&code[rest..]);
    out
}

/// Whether position `i` of code starts a word.
fn starts_word(code: &str, i: usize) -> bool {
    code[..i]
        .chars()
        .next_back()
        .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || ch == '_'))
}
