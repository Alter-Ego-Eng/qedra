//! Concrete fixes for gate diagnostics. The Lean gate's hints say what kind
//! of change helps ("add a condition such as …"); for the common range
//! problems, the exact text can be computed from the model, so the hint
//! becomes the fix itself: the condition with its number, the bounds in
//! order, the initial value that fits. An LLM then repairs in one round
//! instead of guessing a number, and a person sees the answer.

use qed_model::ir::{
    Attribute, BinaryOp, Class, Diagnostic, Expr, ListOp, Model, Parameter, Range, Severity,
};
use qed_model::rules::ModelRule;
use qed_model::tuml::names::{last_segment, words};

/// The diagnostics with concrete hints where one can be computed.
pub fn concrete(model: &Model, diagnostics: &mut [Diagnostic]) {
    for d in diagnostics.iter_mut() {
        // A problem that only follows from an empty range: fixing the range
        // fixes it; any other change here (such as a condition no value
        // meets) would be wrong.
        let rule = ModelRule::from_code(&d.rule);
        if rule != Some(ModelRule::RRangeEmpty)
            && !(rule == Some(ModelRule::BContract) && d.message.contains("empty range"))
            && let Some((a, b)) = empty_range(&d.message)
        {
            d.hint = Some(format!(
                "this follows from the empty range \"from {a} to {b}\": write its bounds in order (\"from {b} to {a}\"); change nothing here"
            ));
            continue;
        }
        let better = match rule {
            Some(ModelRule::REffectRange) => effect_range(model, &d.element, &d.message),
            Some(ModelRule::RRangeEmpty) => range_empty(model, &d.element, &d.message),
            Some(ModelRule::BContract) if d.message.contains("empty range") => {
                range_empty(model, &d.element, &d.message)
            }
            Some(ModelRule::RInitialRange) => initial_range(model, &d.element),
            Some(ModelRule::RInitialRule) => initial_rule(model, &d.element),
            Some(ModelRule::SMExclusive) => exclusive(model, &d.element, &d.message),
            Some(ModelRule::SMReachable) => reachable(model, &d.element),
            _ => None,
        };
        if let Some(h) = better {
            d.hint = Some(h);
        }
    }
    // A postcondition the gate cannot prove on a transition that has another
    // problem (a range an effect leaves, a condition no value meets) most
    // often follows from it: the other's hint is the change to make.
    let others: Vec<(String, String)> = diagnostics
        .iter()
        .filter(|d| !d.rule.starts_with("P.") && d.severity == Severity::Error)
        .map(|d| (d.element.clone(), d.rule.clone()))
        .collect();
    for d in diagnostics.iter_mut() {
        if ModelRule::from_code(&d.rule) != Some(ModelRule::PUnproved) {
            continue;
        }
        // The condition the postcondition needs, when it can be computed,
        // is the fix whatever else is wrong here.
        if let Some(h) = unproved(model, &d.element) {
            d.hint = Some(h);
        } else if let Some((_, rule)) = others.iter().find(|(e, _)| *e == d.element) {
            d.hint = Some(format!(
                "this follows from the {rule} problem of the same transition: fix that one first; change nothing here"
            ));
        }
    }
}

/// `P.Unproved`: the parts of the postcondition that compare one value with
/// a number, read before the event, as the condition to add. The number of
/// a list the transition adds to is one less before it; an attribute the
/// transition does not set, or a value from before the event, reads the
/// same. Parts that the condition already implies are left out.
fn unproved(model: &Model, element: &str) -> Option<String> {
    let t = model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|sm| &sm.transitions)
        .find(|t| t.id == element)?;
    let own = t.guard.as_ref().map(conjuncts).unwrap_or_default();
    let before = |x: &Expr| -> Option<(Expr, i64)> {
        match x {
            Expr::Count { list } => {
                let changes: Vec<_> = t.updates.iter().filter(|u| u.target == *list).collect();
                match changes.as_slice() {
                    [] => Some((x.clone(), 0)),
                    [u] if u.op == ListOp::Append => Some((x.clone(), 1)),
                    _ => None,
                }
            }
            Expr::AttrRef { attr } => (!t.effect.iter().any(|a| a.target == *attr)
                && !t.calls.iter().any(|c| c.target == *attr))
            .then(|| (x.clone(), 0)),
            Expr::Before { attr } => Some((Expr::AttrRef { attr: attr.clone() }, 0)),
            _ => None,
        }
    };
    let implied = |c: &Expr| {
        own.contains(&c) || opposite(c).is_some_and(|n| own.iter().any(|o| excludes(&n, o)))
    };
    let mut parts = Vec::new();
    for part in conjuncts(t.afterwards.as_ref()?) {
        let Some((x, op, k)) = compared(part) else {
            continue;
        };
        let Some((x, shift)) = before(x) else {
            continue;
        };
        let c = Expr::Binary {
            op,
            lhs: Box::new(x),
            rhs: Box::new(Expr::IntLit { value: k - shift }),
        };
        if implied(&c) {
            continue;
        }
        let needed = qed_model::tuml::condition_text(&c).ok()?;
        // A part of the condition that excludes what the postcondition
        // needs: one of the two is wrong, and adding would make the
        // transition never happen.
        if let Some(o) = own.iter().find(|o| excludes(&c, o)) {
            let o = qed_model::tuml::condition_text(o).ok()?;
            return Some(format!(
                "the postcondition needs \"{needed}\" before the event, but the condition says \"{o}\": one of them is wrong (a comparison reversed, a bound moved); correct it"
            ));
        }
        parts.push(needed);
    }
    if parts.is_empty() {
        return None;
    }
    let all = parts.join(" and ");
    Some(match &t.guard {
        None => format!("add the condition \"if {all}\" before \", then\""),
        Some(_) => format!("add \"and {all}\" to its condition (in parentheses if it uses \"or\")"),
    })
}

/// The first `from A to B` in a message with A above B, as written.
fn empty_range(message: &str) -> Option<(String, String)> {
    let number = |w: &str| -> Option<i64> {
        match w.strip_prefix("negative ") {
            Some(n) => n.parse::<i64>().ok().map(|n| -n),
            None => w.parse().ok(),
        }
    };
    // A number as written: `12` or `negative 12`.
    let take = |t: &str| -> Option<String> {
        let (sign, rest) = match t.strip_prefix("negative ") {
            Some(r) => ("negative ", r),
            None => ("", t),
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty()).then(|| format!("{sign}{digits}"))
    };
    let mut rest = message;
    while let Some(at) = rest.find("from ") {
        let after = &rest[at + "from ".len()..];
        if let Some(a) = take(after)
            && let Some(tail) = after[a.len()..].strip_prefix(" to ")
            && let Some(b) = take(tail)
            && let (Some(x), Some(y)) = (number(&a), number(&b))
            && x > y
        {
            return Some((a, b));
        }
        rest = after;
    }
    None
}

fn attribute<'m>(model: &'m Model, id: &str) -> Option<(&'m Class, &'m Attribute)> {
    model
        .classes
        .iter()
        .find_map(|c| c.attrs.iter().find(|a| a.id == id).map(|a| (c, a)))
}

fn the(name: &str) -> String {
    format!("the {}", words(last_segment(name)))
}

/// The interval of a simple value: a number, or a parameter with a range.
fn interval(e: &Expr, params: &[Parameter]) -> Option<(i64, i64)> {
    match e {
        Expr::IntLit { value } => Some((*value, *value)),
        Expr::ParamRef { name } => params
            .iter()
            .find(|p| &p.name == name)
            .and_then(|p| p.range.as_ref())
            .map(|r| (r.min, r.max)),
        _ => None,
    }
}

/// `set the T to the T plus E` (or `minus`): the condition that keeps T in
/// its range for every E; `set the T to P`: the condition on P.
fn effect_range(model: &Model, transition: &str, message: &str) -> Option<String> {
    let t = model.classes.iter().find_map(|c| {
        c.statemachine
            .as_ref()?
            .transitions
            .iter()
            .find(|t| t.id == transition)
    })?;
    let mut conditions = Vec::new();
    for a in &t.effect {
        let Some((_, target)) = attribute(model, &a.target) else {
            continue;
        };
        // A decimal's bounds are counts of its decimals, maybe excluded:
        // the fixes below write whole bounds only.
        let Some(Range { min, max, .. }) = target.range.clone().filter(whole) else {
            continue;
        };
        let name = the(&target.name);
        // A number or sum over the objects of an association has no range
        // (step 28d): there is no condition to add.
        let linked = |e: &Expr| matches!(e, Expr::LinkedCount { .. } | Expr::LinkedSum { .. });
        if message.contains(&format!("that {name} stays within"))
            && qed_model::expr::any(&a.value, &linked)
        {
            return Some(format!(
                "a number or sum over the objects of an association has no range, so {name} cannot be set to it: compare it in a rule or a condition instead (\"… is at most {max}\")"
            ));
        }
        // One diagnostic per attribute: its message starts with the name.
        if !message.starts_with(&format!("{name} may become")) {
            continue;
        }
        let condition = match &a.value {
            Expr::Binary { op, lhs, rhs } => {
                let own = |e: &Expr| matches!(e, Expr::AttrRef { attr } if *attr == a.target);
                let (other, op) = match (op, own(lhs), own(rhs)) {
                    (BinaryOp::Add, true, _) => (rhs, BinaryOp::Add),
                    (BinaryOp::Add, false, true) => (lhs, BinaryOp::Add),
                    (BinaryOp::Sub, true, _) => (rhs, BinaryOp::Sub),
                    // Neither side is the attribute (`the sum of the readings
                    // plus the value`): bound the whole calculation.
                    (BinaryOp::Add | BinaryOp::Sub, _, _) => {
                        let v = qed_model::tuml::value_text(&a.value).ok()?;
                        conditions.push(if *op == BinaryOp::Add {
                            format!("{v} is at most {max}")
                        } else {
                            format!("{v} is at least {min}")
                        });
                        continue;
                    }
                    _ => continue,
                };
                let Some((lo, hi)) = interval(other, &t.event.params) else {
                    // A calculation with another attribute: bound the whole
                    // value, which the gate narrows as one expression.
                    let v = qed_model::tuml::value_text(&a.value).ok()?;
                    conditions.push(match op {
                        BinaryOp::Add => format!("{v} is at most {max}"),
                        _ => format!("{v} is at least {min}"),
                    });
                    continue;
                };
                match op {
                    // T + E ≤ max for every E up to hi; T + E ≥ min for the
                    // least E.
                    BinaryOp::Add if hi > 0 => format!("{name} is at most {}", max - hi),
                    BinaryOp::Add => format!("{name} is at least {}", min - lo),
                    BinaryOp::Sub if hi > 0 => format!("{name} is at least {}", min + hi),
                    _ => format!("{name} is at most {}", max + lo),
                }
            }
            // A value of another object (step 28d): the gate narrows it by
            // a condition on it, as a parameter.
            Expr::Member { attr, .. } => {
                let (_, x) = attribute(model, attr)?;
                let Range {
                    min: lo, max: hi, ..
                } = x.range.clone().filter(whole)?;
                let p = qed_model::tuml::value_text(&a.value).ok()?;
                match (lo < min, hi > max) {
                    (true, true) => format!("{p} is at least {min} and {p} is at most {max}"),
                    (true, false) => format!("{p} is at least {min}"),
                    (false, true) => format!("{p} is at most {max}"),
                    _ => continue,
                }
            }
            Expr::ParamRef { name: p } => {
                let (lo, hi) = interval(&a.value, &t.event.params)?;
                let p = format!("the {}", words(p));
                match (lo < min, hi > max) {
                    (true, true) => format!("{p} is at least {min} and {p} is at most {max}"),
                    (true, false) => format!("{p} is at least {min}"),
                    (false, true) => format!("{p} is at most {max}"),
                    _ => continue,
                }
            }
            _ => continue,
        };
        conditions.push(condition);
    }
    if conditions.is_empty() {
        return None;
    }
    let all = conditions.join(" and ");
    Some(match &t.guard {
        None => format!("add the condition \"if {all}\" before \", then\""),
        Some(_) => format!("add \"and {all}\" to its condition (in parentheses if it uses \"or\")"),
    })
}

/// The opposite of a part of a condition, where it has one: a comparison
/// with a number, or `there is` against `for each`.
fn opposite(e: &Expr) -> Option<Expr> {
    let neg = |op: &BinaryOp| match op {
        BinaryOp::Lt => Some(BinaryOp::Ge),
        BinaryOp::Le => Some(BinaryOp::Gt),
        BinaryOp::Gt => Some(BinaryOp::Le),
        BinaryOp::Ge => Some(BinaryOp::Lt),
        BinaryOp::Eq => Some(BinaryOp::Ne),
        BinaryOp::Ne => Some(BinaryOp::Eq),
        _ => None,
    };
    match e {
        Expr::Binary { op, lhs, rhs }
            if matches!(**lhs, Expr::IntLit { .. }) || matches!(**rhs, Expr::IntLit { .. }) =>
        {
            Some(Expr::Binary {
                op: neg(op)?,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            })
        }
        Expr::Exists { var, list, body } | Expr::ForAll { var, list, body } => {
            let Expr::Binary { op, lhs, rhs } = &**body else {
                return None;
            };
            // Under a quantifier the gate relates only orderings.
            if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                return None;
            }
            let body = Box::new(Expr::Binary {
                op: neg(op)?,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            let (var, list) = (var.clone(), list.clone());
            Some(if matches!(e, Expr::Exists { .. }) {
                Expr::ForAll { var, list, body }
            } else {
                Expr::Exists { var, list, body }
            })
        }
        _ => None,
    }
}

/// A comparison of a calculation with a number, the number on the right.
fn compared(e: &Expr) -> Option<(&Expr, BinaryOp, i64)> {
    let Expr::Binary { op, lhs, rhs } = e else {
        return None;
    };
    if matches!(
        op,
        BinaryOp::And | BinaryOp::Or | BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul
    ) {
        return None;
    }
    match (lhs.as_ref(), rhs.as_ref()) {
        (x, Expr::IntLit { value }) => Some((x, op.clone(), *value)),
        (Expr::IntLit { value }, x) => Some((
            x,
            match op {
                BinaryOp::Lt => BinaryOp::Gt,
                BinaryOp::Le => BinaryOp::Ge,
                BinaryOp::Gt => BinaryOp::Lt,
                BinaryOp::Ge => BinaryOp::Le,
                o => o.clone(),
            },
            *value,
        )),
        _ => None,
    }
}

/// No value meets both conditions, as the gate's `atomsApart` sees it:
/// comparisons of the same calculation with numbers, an enumeration value
/// against another, or a condition against its opposite.
fn excludes(a: &Expr, b: &Expr) -> bool {
    if opposite(a).as_ref() == Some(b) {
        return true;
    }
    let bounds = |op: &BinaryOp, k: i64| match op {
        BinaryOp::Lt => (i64::MIN, k - 1),
        BinaryOp::Le => (i64::MIN, k),
        BinaryOp::Gt => (k + 1, i64::MAX),
        BinaryOp::Ge => (k, i64::MAX),
        BinaryOp::Eq => (k, k),
        _ => (i64::MIN, i64::MAX),
    };
    if let (Some((x, o1, k1)), Some((y, o2, k2))) = (compared(a), compared(b))
        && x == y
    {
        let ((l1, h1), (l2, h2)) = (bounds(&o1, k1), bounds(&o2, k2));
        let ne_eq = k1 == k2
            && matches!(
                (&o1, &o2),
                (BinaryOp::Eq, BinaryOp::Ne) | (BinaryOp::Ne, BinaryOp::Eq)
            );
        return h1 < l2 || h2 < l1 || ne_eq;
    }
    let enum_eq = |e: &Expr| match e {
        Expr::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
        } => match (lhs.as_ref(), rhs.as_ref()) {
            (x, Expr::EnumLit { literal }) | (Expr::EnumLit { literal }, x) => {
                Some((x.clone(), literal.clone()))
            }
            _ => None,
        },
        _ => None,
    };
    matches!((enum_eq(a), enum_eq(b)), (Some((x, l)), Some((y, m))) if x == y && l != m)
}

fn conjuncts(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
        } => {
            let mut v = conjuncts(lhs);
            v.extend(conjuncts(rhs));
            v
        }
        _ => vec![e],
    }
}

/// `SM.Exclusive`: add to this transition the opposite of the first part of
/// its rival's condition that has one.
fn exclusive(model: &Model, element: &str, message: &str) -> Option<String> {
    let transitions = || {
        model
            .classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .flat_map(|sm| &sm.transitions)
    };
    let t = transitions().find(|t| t.id == element)?;
    let rival = transitions().find(|u| {
        u.id != t.id
            && u.source == t.source
            && u.event.name == t.event.name
            && message.contains(&format!(
                "\"on {}, {} becomes {}\"",
                u.event.name,
                last_segment(&u.source),
                last_segment(&u.target)
            ))
    })?;
    let own = t.guard.as_ref().map(conjuncts).unwrap_or_default();
    // An opposite that excludes a part of the transition's own condition
    // would make it never happen (`SM.Never`): not a repair.
    let Some(part) = conjuncts(rival.guard.as_ref()?)
        .into_iter()
        .filter_map(opposite)
        .find(|p| !own.iter().any(|o| excludes(p, o)))
    else {
        return Some(format!(
            "no opposite of a part of the condition of \"on {}, {} becomes {}\" fits this condition: they overlap, so one of them is probably wrong (a comparison reversed, a bound moved); change one so that a part of each excludes the other",
            rival.event.name,
            last_segment(&rival.source),
            last_segment(&rival.target)
        ));
    };
    let text = qed_model::tuml::condition_text(&part).ok()?;
    Some(match &t.guard {
        None => format!("add the condition \"if {text}\" before \", then\""),
        Some(_) => {
            format!("add \"and {text}\" to its condition (in parentheses if it uses \"or\")")
        }
    })
}

/// Whether a range has whole bounds, both included: what the fixes write.
fn whole(r: &Range) -> bool {
    r.decimals.is_none() && !r.min_excluded && !r.max_excluded
}

/// The bounds in order: from the message (`(from 1200 to 1) is empty`) for
/// attributes and event parameters; for a contract, from its first
/// parameter or result whose range is empty.
fn range_empty(model: &Model, element: &str, message: &str) -> Option<String> {
    let order = |r: &Range| {
        (r.min > r.max)
            .then(|| format!("write the bounds in order: \"from {} to {}\"", r.max, r.min))
    };
    if let Some(op) = model
        .operations
        .iter()
        .find(|o| o.id == element || o.name == element)
    {
        return op
            .params
            .iter()
            .chain(std::iter::once(&op.result))
            .filter_map(|p| p.range.as_ref())
            .find_map(order);
    }
    let inner = message.split("(from ").nth(1)?.split(')').next()?;
    let (a, b) = inner.split_once(" to ")?;
    let num = |x: &str| -> Option<i64> {
        match x.strip_prefix("negative ") {
            Some(n) => n.parse::<i64>().ok().map(|n| -n),
            None => x.parse().ok(),
        }
    };
    order(&Range::whole(num(a)?, num(b)?))
}

/// Whether an event is named after a state (`deliver` and `Delivered`,
/// `filter` and `Filtering`, `pause` and `Paused`).
fn named_after(event: &str, state: &str) -> bool {
    let (e, s) = (event.to_lowercase(), state.to_lowercase());
    let stem = e.strip_suffix('e').unwrap_or(&e);
    e.len() >= 4 && !e.contains(' ') && s.starts_with(stem)
}

/// A state no transition reaches: one reached from another such state
/// follows from it; otherwise, when exactly one transition has an event
/// named after the state and goes elsewhere, it is the likely one (a target
/// written wrong).
fn reachable(model: &Model, element: &str) -> Option<String> {
    let m = model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .find(|m| m.states.iter().any(|s| s.id == element))?;
    let name = |id: &str| m.states.iter().find(|s| s.id == id).map(|s| s.name.clone());
    let lost = name(element)?;
    // Reached from another state, which no transition reaches either: that
    // one is the problem.
    if let Some(t) = m
        .transitions
        .iter()
        .find(|t| t.target == element && t.source != element)
    {
        let from = name(&t.source)?;
        return Some(format!(
            "this follows from {from}, which cannot be reached either (on {}, {from} becomes {lost}); change nothing here",
            t.event.name
        ));
    }
    let mut near = m
        .transitions
        .iter()
        .filter(|t| t.target != element && named_after(&t.event.name, &lost));
    let t = near.next()?;
    if near.next().is_some() {
        return None;
    }
    let (from, to) = (name(&t.source)?, name(&t.target)?);
    Some(format!(
        "in the transition on {}, write \"{from} becomes {lost}\" instead of \"{from} becomes {to}\", or add a transition that ends in {lost}",
        t.event.name
    ))
}

fn initial_range(model: &Model, element: &str) -> Option<String> {
    let (_, a) = attribute(model, element)?;
    let r = a.range.as_ref().filter(|r| whole(r))?;
    let Some(Expr::IntLit { value }) = a.initial else {
        return None;
    };
    if r.min > r.max {
        return None; // R.RangeEmpty says how to fix the range first.
    }
    let fit = value.clamp(r.min, r.max);
    (fit != value)
        .then(|| format!("write \"initially {fit}\", or widen the range to include {value}"))
}

/// A value of a new object: what its initial values and empty lists fix.
#[derive(Debug, Clone, PartialEq)]
enum New {
    Int(i64),
    Enum(String),
}

fn new_value(model: &Model, e: &Expr) -> Option<New> {
    let attr = |id: &str| {
        model
            .classes
            .iter()
            .find_map(|c| c.attrs.iter().find(|a| a.id == id))
    };
    let int = |e: &Expr| match new_value(model, e) {
        Some(New::Int(v)) => Some(v),
        _ => None,
    };
    Some(match e {
        Expr::IntLit { value } => New::Int(*value),
        Expr::EnumLit { literal } => New::Enum(literal.clone()),
        Expr::AttrRef { attr: a } => {
            let a = attr(a)?;
            if a.multiplicity.upper != Some(1) {
                return None;
            }
            new_value(model, a.initial.as_ref()?)?
        }
        Expr::Count { list } | Expr::Sum { list } => {
            (attr(list)?.multiplicity.upper != Some(1)).then_some(New::Int(0))?
        }
        Expr::Length { text } => match text.as_ref() {
            Expr::StringLit { value } => New::Int(value.chars().count() as i64),
            _ => return None,
        },
        Expr::Unary {
            op: qed_model::ir::UnaryOp::Neg,
            operand,
        } => New::Int(int(operand)?.checked_neg()?),
        Expr::Binary { op, lhs, rhs } => {
            let (l, r) = (int(lhs)?, int(rhs)?);
            New::Int(match op {
                BinaryOp::Add => l.checked_add(r)?,
                BinaryOp::Sub => l.checked_sub(r)?,
                BinaryOp::Mul => l.checked_mul(r)?,
                _ => return None,
            })
        }
        _ => return None,
    })
}

/// `R.InitialRule`: when a part of the rule (joined by `and`) compares a
/// single-valued attribute with what a new object already fixes, the initial
/// value that meets it (`the total is equal to the sum of the readings`:
/// "initially 0").
fn initial_rule(model: &Model, element: &str) -> Option<String> {
    let rule = model
        .classes
        .iter()
        .find_map(|c| c.invariants.iter().find(|i| i.id == element))?;
    fn parts(e: &Expr) -> Vec<&Expr> {
        match e {
            Expr::Binary {
                op: BinaryOp::And,
                lhs,
                rhs,
            } => [parts(lhs), parts(rhs)].concat(),
            e => vec![e],
        }
    }
    for part in parts(&rule.expr) {
        let Expr::Binary { op, lhs, rhs } = part else {
            continue;
        };
        let (a, other, op) = match (lhs.as_ref(), rhs.as_ref()) {
            (Expr::AttrRef { attr }, e) => (attr, e, op.clone()),
            (e, Expr::AttrRef { attr }) => (
                attr,
                e,
                match op {
                    BinaryOp::Lt => BinaryOp::Gt,
                    BinaryOp::Le => BinaryOp::Ge,
                    BinaryOp::Gt => BinaryOp::Lt,
                    BinaryOp::Ge => BinaryOp::Le,
                    o => o.clone(),
                },
            ),
            _ => continue,
        };
        let Some((_, x)) = attribute(model, a) else {
            continue;
        };
        if x.multiplicity.upper != Some(1) || x.initial.is_none() {
            continue;
        }
        let (Some(now), Some(target)) = (
            new_value(model, &Expr::AttrRef { attr: a.clone() }),
            new_value(model, other),
        ) else {
            continue;
        };
        let value = match (&now, &target, &op) {
            (New::Enum(n), New::Enum(t), BinaryOp::Eq) if n != t => last_segment(t).to_string(),
            (New::Int(n), New::Int(t), _) => {
                let want = match op {
                    BinaryOp::Eq if n != t => *t,
                    BinaryOp::Le if n > t => *t,
                    BinaryOp::Lt if n >= t => t - 1,
                    BinaryOp::Ge if n < t => *t,
                    BinaryOp::Gt if n <= t => t + 1,
                    _ => continue,
                };
                if let Some(r) = &x.range
                    && (want < r.min || want > r.max)
                {
                    continue;
                }
                want.to_string()
            }
            _ => continue,
        };
        return Some(format!(
            "write \"initially {value}\" for {}, so that a new {} meets the rule",
            the(&x.id),
            rule.id.rsplit_once('.').map_or("object", |p| p.0)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use qed_model::ir::Severity;
    use qed_model::tuml;

    fn diag(element: &str, rule: &str, message: &str) -> Diagnostic {
        Diagnostic {
            element: element.into(),
            rule: rule.into(),
            severity: Severity::Error,
            message: message.into(),
            hint: Some("generic".into()),
        }
    }

    const M: &str = "Model M, version 1.\n\nA Tank has:\n  - level: integer from 0 to 100, initially 120\n  - low: integer from 10 to 1, initially 5\n\nState machine Use for a Tank:\n  - states: Open (initial)\n  - on fill with amount (integer from 1 to 20), Open becomes Open, then set the level to the level plus the amount\n  - on drain with amount (integer from 1 to 30), Open becomes Open if the low is at least 1, then set the level to the level minus the amount\n  - on put with value (integer from 0 to 150), Open becomes Open, then set the level to the value\n  - on refill, Open becomes Open, then set the level to the level plus the low\n  - on spill, Open becomes Open, then set the level to the level minus the low\n";

    fn hint(element: &str, rule: &str) -> String {
        let m = tuml::parse(M).unwrap();
        let message = if rule == "R.RangeEmpty" {
            "the range of the low (from 10 to 1) is empty"
        } else if element.contains("put") {
            "the level may become anything from 0 to 150"
        } else {
            "the level may become anything"
        };
        let mut d = [diag(element, rule, message)];
        concrete(&m, &mut d);
        d[0].hint.clone().unwrap()
    }

    #[test]
    fn a_value_of_another_object_gets_its_condition() {
        let m = tuml::parse(
            "Model M, version 1.\n\nA Customer has:\n  - limit: integer from 0 to 150, initially 20\n\nAn Order has:\n  - quota: integer from 0 to 100, initially 0\n\nState machine Flow for an Order:\n  - states: Open (initial), Done (final)\n  - on close, Open becomes Done, then set the quota to the limit of the customer\n\nAssociation Places:\n  - customer: Customer\n  - orders: list of Order\n",
        )
        .unwrap();
        let mut d = [diag(
            "Order.Flow[Open->Done on close]",
            "R.EffectRange",
            "the quota may become anything from 0 to 150",
        )];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "add the condition \"if the limit of the customer is at most 100\" before \", then\""
            )
        );
    }

    #[test]
    fn a_sum_over_objects_is_not_stored() {
        let m = tuml::parse(
            "Model M, version 1.\n\nA Truck has:\n  - load: integer from 0 to 1000, initially 0\n\nState machine Trip for a Truck:\n  - states: Parked (initial), Loaded (final)\n  - on weigh, Parked becomes Loaded, then set the load to (the sum, for each crate of the crates, of the weight of the crate)\n\nA Crate has:\n  - weight: integer from 1 to 10\n\nAssociation Carries:\n  - truck: Truck\n  - crates: list of Crate\n",
        )
        .unwrap();
        let mut d = [diag(
            "Truck.Trip[Parked->Loaded on weigh]",
            "R.EffectRange",
            "cannot show that the load stays within its range (from 0 to 1000): the value uses a number without a range",
        )];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "a number or sum over the objects of an association has no range, so the load cannot be set to it: compare it in a rule or a condition instead (\"… is at most 1000\")"
            )
        );
    }

    #[test]
    fn effect_ranges_get_their_condition() {
        assert_eq!(
            hint("Tank.Use[Open->Open on fill]", "R.EffectRange"),
            "add the condition \"if the level is at most 80\" before \", then\""
        );
        assert_eq!(
            hint("Tank.Use[Open->Open on drain]", "R.EffectRange"),
            "add \"and the level is at least 30\" to its condition (in parentheses if it uses \"or\")"
        );
        assert_eq!(
            hint("Tank.Use[Open->Open on put]", "R.EffectRange"),
            "add the condition \"if the value is at most 100\" before \", then\""
        );
    }

    #[test]
    fn unproved_postconditions_get_the_condition_they_need() {
        const W: &str = "Model Window, version 1.\n\nA Window has:\n  - samples: list of at most 4 integer from 0 to 100\n\nState machine Filling for a Window:\n  - states: Open (initial)\n  - on add with value (integer from 0 to 100), Open becomes Open if the number of the samples is less than 4, then add the value to the samples, afterwards the number of the samples is at most 3\n  - on put with value (integer from 0 to 100), Open becomes Open if the number of the samples is at least 3, then add the value to the samples, afterwards the number of the samples is at most 3\n";
        let m = tuml::parse(W).unwrap();
        let mut d = [
            diag("Window.Filling[Open->Open on add]", "P.Unproved", ""),
            diag("Window.Filling[Open->Open on put]", "P.Unproved", ""),
        ];
        concrete(&m, &mut d);
        // One value is added: the number before the event is one less.
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "add \"and the number of the samples is at most 2\" to its condition (in parentheses if it uses \"or\")"
            )
        );
        // What it needs contradicts the condition: say which part.
        assert_eq!(
            d[1].hint.as_deref(),
            Some(
                "the postcondition needs \"the number of the samples is at most 2\" before the event, but the condition says \"the number of the samples is at least 3\": one of them is wrong (a comparison reversed, a bound moved); correct it"
            )
        );
    }

    #[test]
    fn calculations_with_attributes_are_bounded_whole() {
        assert_eq!(
            hint("Tank.Use[Open->Open on refill]", "R.EffectRange"),
            "add the condition \"if the level plus the low is at most 100\" before \", then\""
        );
        assert_eq!(
            hint("Tank.Use[Open->Open on spill]", "R.EffectRange"),
            "add the condition \"if the level minus the low is at least 0\" before \", then\""
        );
    }

    #[test]
    fn problems_that_follow_from_an_empty_range_say_so() {
        let m = tuml::parse(M).unwrap();
        let mut d = [diag(
            "Tank.Use[Open->Open on fill]",
            "R.EffectRange",
            "the level may become anything from 1 to 20, outside its range (from 20 to negative 3)",
        )];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "this follows from the empty range \"from 20 to negative 3\": write its bounds in order (\"from negative 3 to 20\"); change nothing here"
            )
        );
        assert_eq!(empty_range("outside its range (from 0 to 1200)"), None);
        assert_eq!(
            empty_range(
                "median may give anything from 0 to 4095, but the filtered holds values from 4095 to 0"
            ),
            Some(("4095".into(), "0".into()))
        );
    }

    #[test]
    fn rivals_get_the_opposite_of_a_part_of_the_other_condition() {
        let m = tuml::parse(include_str!("../../../model/fixtures/gate/rivals.tuml")).unwrap();
        let mut d = [
            diag(
                "Tank.Use[Open->Open on fill]",
                "SM.Exclusive",
                "\"on fill, Open becomes Open\" and \"on fill, Open becomes Full\" may both be able to happen",
            ),
            diag(
                "Tank.Use[Full->Open on close]",
                "SM.Exclusive",
                "\"on close, Full becomes Open\" and \"on close, Full becomes Full\" may both be able to happen",
            ),
        ];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "add \"and the level is less than 90\" to its condition (in parentheses if it uses \"or\")"
            )
        );
        assert_eq!(
            d[1].hint.as_deref(),
            Some("add the condition \"if the level is greater than 10\" before \", then\"")
        );
    }

    #[test]
    fn an_unreachable_state_points_at_the_transition_named_after_it() {
        let m = tuml::parse(
            "Model M, version 1.\n\nAn Order has:\n  - total: integer\n\nState machine Life for an Order:\n  - states: Draft (initial), Placed, Delivered (final)\n  - on place, Draft becomes Placed\n  - on deliver, Placed becomes Draft\n",
        )
        .unwrap();
        let mut d = [diag("Order.Life.Delivered", "SM.Reachable", "unreachable")];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "in the transition on deliver, write \"Placed becomes Delivered\" instead of \"Placed becomes Draft\", or add a transition that ends in Delivered"
            )
        );
        let m = tuml::parse(
            "Model M, version 1.\n\nAn Order has:\n  - total: integer\n\nState machine Life for an Order:\n  - states: Draft (initial), Placed, Delivered (final)\n  - on deliver, Placed becomes Delivered\n",
        )
        .unwrap();
        let mut d = [diag("Order.Life.Delivered", "SM.Reachable", "unreachable")];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some(
                "this follows from Placed, which cannot be reached either (on deliver, Placed becomes Delivered); change nothing here"
            )
        );
        assert!(named_after("pause", "Paused") && named_after("sample", "Sampling"));
        assert!(!named_after("pay", "Paid") && !named_after("tick", "Running"));
    }

    #[test]
    fn bounds_and_initial_values() {
        assert_eq!(
            hint("Tank.low", "R.RangeEmpty"),
            "write the bounds in order: \"from 1 to 10\""
        );
        assert_eq!(
            hint("Tank.level", "R.InitialRange"),
            "write \"initially 100\", or widen the range to include 120"
        );
        assert_eq!(hint("Tank.level", "S.Other"), "generic");
    }

    #[test]
    fn overlapping_rivals_are_not_given_a_condition_that_never_holds() {
        let m = tuml::parse(
            "Model M, version 1.\n\nA Tank has:\n  - level: integer from 0 to 100\n\nState machine Use for a Tank:\n  - states: Open (initial), Full\n  - on fill, Open becomes Full if the level is at most 50\n  - on fill, Open becomes Open if the level is at most 50\n",
        )
        .unwrap();
        let mut d = [diag(
            "Tank.Use[Open->Open on fill]",
            "SM.Exclusive",
            "\"on fill, Open becomes Open\" and \"on fill, Open becomes Full\" may both be able to happen",
        )];
        concrete(&m, &mut d);
        let h = d[0].hint.as_deref().unwrap();
        assert!(
            h.starts_with(
                "no opposite of a part of the condition of \"on fill, Open becomes Full\""
            ),
            "{h}"
        );
    }

    #[test]
    fn a_rule_a_new_object_breaks_gets_the_initial_value_that_meets_it() {
        let m = tuml::parse(
            "Model M, version 1.\n\nA Window has:\n  - readings: list of at most 8 integer from 0 to 1000\n  - total: integer from 0 to 8000, initially 7\n\nRule \"the total is the sum\" for a Window:\n  the total is equal to the sum of the readings.\n",
        )
        .unwrap();
        let mut d = [diag(
            "Window.theTotalIsTheSum",
            "R.InitialRule",
            "a new Window breaks the rule",
        )];
        concrete(&m, &mut d);
        assert_eq!(
            d[0].hint.as_deref(),
            Some("write \"initially 0\" for the total, so that a new Window meets the rule")
        );
    }
}
