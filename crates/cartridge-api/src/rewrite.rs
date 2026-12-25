//! Rewrites between procedures (step 21d): what a target language lacks is
//! emulated by rewriting procedures, values and selections into forms the
//! language has, before printing. The target model chooses them
//! (`Emulated:` in `model/targets/*.tuml`); printers then translate the
//! result and decide nothing.
//!
//! **Lists unrolled** (`Rewrite::UnrolledLists`): a list of at most N is
//! stored as N values, one per position, and a count. Every reading of the
//! list becomes a reading of its positions:
//! - `the sum of L` is `(0 < count ? L[0] : 0) + … + (N-1 < count ? L[N-1] : 0)`;
//! - `there is an x of L such that C` is
//!   `(0 < count and C[x := L[0]]) or … or (N-1 < count and C[x := L[N-1]])`;
//! - `for each x of L, C` is `(0 >= count or C[x := L[0]]) and …`;
//! - adding a value stores it at the position equal to the count, then
//!   stores the count plus 1; emptying the list stores a count of 0.
//!
//! A position at or beyond the count is never read unguarded, so what it
//! holds does not matter. `qed-sim` checks the rewrite back to back with the
//! model on every model of the repository.
//!
//! **Quantifiers as loops** (`Rewrite::QuantifiersAsLoops`): `there is …`,
//! `for each …` and `the sum of …` become [`Value::Loop`]s, functions with a
//! bounded loop over the list, each stating the names its condition reads
//! besides the element (`captured`): the event's arguments first, in their
//! order, then the elements of enclosing loops, outermost first. The C
//! printer writes each as a static function and calls it with those names.
//!
//! Whatever the target, each sum over a list and each value computed in
//! rounds then carries the intervals found from the ranges it reads
//! ([`intervals`]): what the generated loop's invariants state.

use std::collections::BTreeMap;

use qed_model::ir::Model;
use qed_model::procedure::{Argument, Bounds, Branch, Fold, Operator, Procedures, Store, Value};
use qed_model::target::{Rewrite, Target};

use crate::CartridgeError;
use crate::bounded::unsupported;

/// The most elements of each list attribute with a maximum, by id.
pub type Capacities = BTreeMap<String, i64>;

/// The capacities of the lists of a model.
pub fn capacities(model: &Model) -> Capacities {
    model
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .filter_map(|a| match (a.multiplicity.lower, a.multiplicity.upper) {
            (1, Some(1)) | (0, Some(1)) => None,
            (_, Some(n)) => Some((a.id.clone(), n)),
            _ => None,
        })
        .collect()
}

/// Whether the target unrolls lists.
pub fn unrolls(target: &Target) -> bool {
    target
        .emulations
        .iter()
        .any(|e| e.rewrite == Rewrite::UnrolledLists)
}

/// The target's rewrites applied to procedures, in the order it lists them.
pub fn procedures(
    model: &Model,
    target: &Target,
    mut p: Procedures,
) -> Result<Procedures, CartridgeError> {
    for e in &target.emulations {
        match e.rewrite {
            Rewrite::UnrolledLists => p = unrolled(model, p)?,
            Rewrite::QuantifiersAsLoops => {
                for m in &mut p.machines {
                    for procedure in &mut m.procedures {
                        let names: Vec<String> =
                            procedure.arguments.iter().map(|a| a.name.clone()).collect();
                        let l = |v: &Value| loops(v, &names, &[]);
                        for b in &mut procedure.branches {
                            b.condition = b.condition.as_ref().map(l);
                            b.afterwards = b.afterwards.as_ref().map(l);
                            for w in &mut b.writes {
                                w.value = l(&w.value);
                            }
                            for u in &mut b.updates {
                                u.value = u.value.as_ref().map(l);
                            }
                            for c in &mut b.calls {
                                c.arguments = c.arguments.iter().map(l).collect();
                            }
                            for st in &mut b.stores {
                                st.when = st.when.as_ref().map(l);
                                st.value = l(&st.value);
                            }
                        }
                    }
                }
            }
        }
    }
    // A rule reads no argument: rewritten as one value.
    for r in &mut p.rules {
        r.value = value(model, target, &r.value);
    }
    // An operation's cases read its parameters.
    for c in &mut p.computations {
        let Some(o) = model.operations.iter().find(|o| o.id == c.operation) else {
            continue;
        };
        let names: Vec<String> = o.params.iter().map(|p| p.name.clone()).collect();
        for a in &mut c.cases {
            a.condition = a
                .condition
                .as_ref()
                .map(|v| value_in(model, target, v, &names, &[]));
            a.result = a
                .result
                .as_ref()
                .map(|v| value_in(model, target, v, &names, &[]));
        }
    }
    // A query's condition reads its parameters and the list's element.
    for sel in &mut p.selections {
        let Some(q) = model.queries.iter().find(|q| q.id == sel.query) else {
            continue;
        };
        let names: Vec<String> = q.params.iter().map(|p| p.name.clone()).collect();
        let scope = [sel.element.clone()];
        sel.condition = sel
            .condition
            .as_ref()
            .map(|c| value_in(model, target, c, &names, &scope));
    }
    let ranges = ranges(model);
    let capacities = capacities(model);
    for m in &mut p.machines {
        for procedure in &mut m.procedures {
            let arguments = procedure.arguments.clone();
            for b in &mut procedure.branches {
                let mut values: Vec<&mut Value> = Vec::new();
                values.extend(b.condition.as_mut());
                values.extend(b.afterwards.as_mut());
                values.extend(b.writes.iter_mut().map(|w| &mut w.value));
                values.extend(b.updates.iter_mut().filter_map(|u| u.value.as_mut()));
                values.extend(b.calls.iter_mut().flat_map(|c| c.arguments.iter_mut()));
                for st in &mut b.stores {
                    values.extend(st.when.as_mut());
                    values.push(&mut st.value);
                }
                for v in values {
                    intervals(&ranges, &capacities, &arguments, v);
                }
            }
        }
    }
    for r in &mut p.rules {
        intervals(&ranges, &capacities, &[], &mut r.value);
    }
    Ok(p)
}

/// The range of each integer attribute, by id.
fn ranges(model: &Model) -> BTreeMap<String, crate::intervals::Iv> {
    model
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .filter_map(|a| {
            let r = a.range.as_ref()?;
            Some((
                a.id.clone(),
                crate::intervals::Iv {
                    lo: r.min,
                    hi: r.max,
                },
            ))
        })
        .collect()
}

/// Each sum over a list and each value computed in rounds within a value,
/// with the intervals found from the ranges of the fields and of the
/// event's `arguments` it reads (none are known of other names).
fn intervals(
    ranges: &BTreeMap<String, crate::intervals::Iv>,
    capacities: &Capacities,
    arguments: &[Argument],
    v: &mut Value,
) {
    use crate::intervals::{Iv, bound, rounds};
    for c in v.children_mut() {
        intervals(ranges, capacities, arguments, c);
    }
    let field = |a: &str| ranges.get(a).copied();
    let argument = |n: &str| {
        let r = arguments.iter().find(|a| a.name == n)?.range.as_ref()?;
        Some(Iv {
            lo: r.min,
            hi: r.max,
        })
    };
    let bounds = |i: Iv| Bounds {
        min: i.lo,
        max: i.hi,
    };
    match v {
        Value::Accumulate {
            variable,
            list,
            value,
            bounds: out,
            sum_bounds,
        } => {
            let leaf = |x: &Value| match x {
                Value::Name { name } if name == variable => field(list),
                Value::Field { attribute } => field(attribute),
                Value::Name { name } => argument(name),
                _ => None,
            };
            let each = bound(value, &leaf);
            *out = each.map(bounds);
            // At most the capacity of elements, none for an empty list.
            *sum_bounds = each
                .zip(capacities.get(list.as_str()))
                .map(|(e, n)| Bounds {
                    min: n * e.lo.min(0),
                    max: n * e.hi.max(0),
                });
        }
        Value::Repeat {
            var,
            start,
            step,
            stop,
            rounds: n,
            start_bounds,
            variable_bounds,
            stop_bounds,
        } => {
            let leaf = |x: &Value| match x {
                Value::Field { attribute } => field(attribute),
                Value::Name { name } => argument(name),
                _ => None,
            };
            let found = bound(start, &leaf)
                .and_then(|s0| rounds(var, s0, step, stop, *n, &leaf).map(|r| (s0, r)));
            *start_bounds = found.map(|(s0, _)| bounds(s0));
            *variable_bounds = found.map(|(_, r)| bounds(r.variable));
            *stop_bounds = found
                .filter(|(_, r)| r.ends && !r.at_stop.empty())
                .map(|(_, r)| bounds(r.at_stop));
        }
        _ => {}
    }
}

/// Procedures with their lists unrolled, whatever the target.
pub fn unrolled(model: &Model, mut p: Procedures) -> Result<Procedures, CartridgeError> {
    let caps = capacities(model);
    for m in &mut p.machines {
        for procedure in &mut m.procedures {
            for b in &mut procedure.branches {
                *b = branch(&caps, b)?;
            }
        }
    }
    for s in &mut p.selections {
        s.positions = selection(&caps, &s.list, &s.element, s.condition.as_ref());
    }
    Ok(p)
}

/// The target's rewrites applied to one value with no names in scope (a
/// rule).
pub fn value(model: &Model, target: &Target, v: &Value) -> Value {
    value_in(model, target, v, &[], &[])
}

/// The target's rewrites applied to one value read where `arguments` (an
/// operation's or a query's parameters, in order) and `scope` (elements of
/// enclosing loops, outermost first) are names.
pub fn value_in(
    model: &Model,
    target: &Target,
    v: &Value,
    arguments: &[String],
    scope: &[String],
) -> Value {
    let mut v = v.clone();
    for e in &target.emulations {
        match e.rewrite {
            Rewrite::UnrolledLists => v = unroll(&capacities(model), &v),
            Rewrite::QuantifiersAsLoops => v = loops(&v, arguments, scope),
        }
    }
    v
}

/// A value with its quantifiers and sums as loops. `arguments` are the
/// names of the event's arguments, in order; `scope` the elements of the
/// enclosing loops, outermost first.
pub fn loops(v: &Value, arguments: &[String], scope: &[String]) -> Value {
    let go = |x: &Value| Box::new(loops(x, arguments, scope));
    match v {
        Value::Total { list } => Value::Loop {
            fold: Fold::Sum,
            variable: None,
            list: list.clone(),
            condition: None,
            captured: Vec::new(),
            start: None,
        },
        Value::Pick {
            list,
            largest,
            empty,
        } => Value::Loop {
            fold: if *largest {
                Fold::Largest
            } else {
                Fold::Smallest
            },
            variable: None,
            list: list.clone(),
            condition: None,
            captured: Vec::new(),
            start: Some(*empty),
        },
        Value::Exists {
            variable,
            list,
            condition,
        }
        | Value::ForAll {
            variable,
            list,
            condition,
        } => {
            let reads = |n: &String| n != variable && crate::procedure::uses_name(condition, n);
            let mut captured: Vec<String> = arguments
                .iter()
                .filter(|a| !scope.contains(a) && reads(a))
                .cloned()
                .collect();
            captured.extend(scope.iter().filter(|n| reads(n)).cloned());
            let mut inner = scope.to_vec();
            inner.push(variable.clone());
            Value::Loop {
                fold: if matches!(v, Value::Exists { .. }) {
                    Fold::Any
                } else {
                    Fold::Every
                },
                variable: Some(variable.clone()),
                list: list.clone(),
                condition: Some(Box::new(loops(condition, arguments, &inner))),
                captured,
                start: None,
            }
        }
        Value::Unary { operator, operand } => Value::Unary {
            operator: operator.clone(),
            operand: go(operand),
        },
        Value::Binary {
            operator,
            left,
            right,
        } => Value::Binary {
            operator: operator.clone(),
            left: go(left),
            right: go(right),
        },
        Value::Length { text } => Value::Length { text: go(text) },
        Value::Contains { text, part } => Value::Contains {
            text: go(text),
            part: go(part),
        },
        Value::Choice {
            condition,
            chosen,
            other,
        } => Value::Choice {
            condition: go(condition),
            chosen: go(chosen),
            other: go(other),
        },
        // Inside a sum or rounds, their variable is an element of an
        // enclosing loop for the quantifiers there (the rounds' variable
        // only in their step and stop).
        Value::Accumulate {
            variable,
            list,
            value,
            bounds,
            sum_bounds,
        } => Value::Accumulate {
            variable: variable.clone(),
            list: list.clone(),
            value: Box::new(loops(value, arguments, &within(scope, variable))),
            bounds: bounds.clone(),
            sum_bounds: sum_bounds.clone(),
        },
        Value::Repeat {
            var,
            start,
            step,
            stop,
            ..
        } => {
            let inner = within(scope, var);
            let mut r = v.clone();
            if let Value::Repeat {
                start: s,
                step: t,
                stop: u,
                ..
            } = &mut r
            {
                **s = loops(start, arguments, scope);
                **t = loops(step, arguments, &inner);
                **u = loops(stop, arguments, &inner);
            }
            r
        }
        other => other.clone(),
    }
}

/// The scope with `variable` innermost.
fn within(scope: &[String], variable: &str) -> Vec<String> {
    let mut inner = scope.to_vec();
    inner.push(variable.to_string());
    inner
}

fn int(value: i64) -> Value {
    Value::Constant { value }
}

fn binary(operator: Operator, left: Value, right: Value) -> Value {
    Value::Binary {
        operator,
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn count(list: &str) -> Value {
    Value::Count {
        list: list.to_string(),
    }
}

fn element(list: &str, position: i64) -> Value {
    Value::Element {
        list: list.to_string(),
        position,
    }
}

/// Whether position `i` holds an element: `i < count`.
pub fn held(list: &str, i: i64) -> Value {
    binary(Operator::Lt, int(i), count(list))
}

/// `parts` joined by `operator`, left to right; `empty` when there are none.
/// The largest (or smallest) of values, compared in pairs, then the winners
/// in pairs: each value is written twice per round, so the value grows as
/// n², not 2ⁿ as a running best would.
fn tournament(largest: bool, mut parts: Vec<Value>, empty: Value) -> Value {
    if parts.is_empty() {
        return empty;
    }
    let keep = if largest { Operator::Ge } else { Operator::Le };
    while parts.len() > 1 {
        let mut next = Vec::new();
        let mut it = parts.into_iter();
        while let Some(a) = it.next() {
            match it.next() {
                Some(b) => next.push(Value::Choice {
                    condition: Box::new(binary(keep.clone(), a.clone(), b.clone())),
                    chosen: Box::new(a),
                    other: Box::new(b),
                }),
                None => next.push(a),
            }
        }
        parts = next;
    }
    parts.pop().expect("one value")
}

fn chain(operator: Operator, parts: Vec<Value>, empty: Value) -> Value {
    parts
        .into_iter()
        .reduce(|l, r| binary(operator.clone(), l, r))
        .unwrap_or(empty)
}

/// For each position of a list, whether its element is held and meets a
/// condition naming it `variable`: how a query of a list is answered when
/// lists are unrolled.
pub fn selection(
    caps: &Capacities,
    list: &str,
    variable: &str,
    condition: Option<&Value>,
) -> Vec<Value> {
    let n = caps.get(list).copied().unwrap_or(0);
    (0..n)
        .map(|i| match condition {
            None => held(list, i),
            Some(c) => binary(
                Operator::And,
                held(list, i),
                substitute(&unroll(caps, c), variable, &element(list, i)),
            ),
        })
        .collect()
}

/// A value with its lists unrolled.
pub fn unroll(caps: &Capacities, v: &Value) -> Value {
    let go = |x: &Value| Box::new(unroll(caps, x));
    match v {
        Value::Pick {
            list,
            largest,
            empty,
        } => {
            // A value not held counts as `empty`, the end of the range
            // every held value lies within: it never wins.
            let n = caps.get(list).copied().unwrap_or(0);
            tournament(
                *largest,
                (0..n)
                    .map(|i| Value::Choice {
                        condition: Box::new(held(list, i)),
                        chosen: Box::new(element(list, i)),
                        other: Box::new(int(*empty)),
                    })
                    .collect(),
                int(*empty),
            )
        }
        Value::Total { list } => {
            let n = caps.get(list).copied().unwrap_or(0);
            chain(
                Operator::Add,
                (0..n)
                    .map(|i| Value::Choice {
                        condition: Box::new(held(list, i)),
                        chosen: Box::new(element(list, i)),
                        other: Box::new(int(0)),
                    })
                    .collect(),
                int(0),
            )
        }
        Value::Exists {
            variable,
            list,
            condition,
        } => chain(
            Operator::Or,
            selection(caps, list, variable, Some(condition)),
            Value::Truth { value: false },
        ),
        Value::ForAll {
            variable,
            list,
            condition,
        } => {
            let n = caps.get(list).copied().unwrap_or(0);
            let body = unroll(caps, condition);
            chain(
                Operator::And,
                (0..n)
                    .map(|i| {
                        binary(
                            Operator::Or,
                            binary(Operator::Ge, int(i), count(list)),
                            substitute(&body, variable, &element(list, i)),
                        )
                    })
                    .collect(),
                Value::Truth { value: true },
            )
        }
        Value::Unary { operator, operand } => Value::Unary {
            operator: operator.clone(),
            operand: go(operand),
        },
        Value::Binary {
            operator,
            left,
            right,
        } => Value::Binary {
            operator: operator.clone(),
            left: go(left),
            right: go(right),
        },
        Value::Length { text } => Value::Length { text: go(text) },
        Value::Contains { text, part } => Value::Contains {
            text: go(text),
            part: go(part),
        },
        Value::Choice {
            condition,
            chosen,
            other,
        } => Value::Choice {
            condition: go(condition),
            chosen: go(chosen),
            other: go(other),
        },
        other => other.clone(),
    }
}

/// `v` with every reading of the name replaced by `by`. Quantifiers are
/// unrolled first, so no inner one rebinds the name.
fn substitute(v: &Value, name: &str, by: &Value) -> Value {
    let go = |x: &Value| Box::new(substitute(x, name, by));
    match v {
        Value::Name { name: n } if n == name => by.clone(),
        Value::Unary { operator, operand } => Value::Unary {
            operator: operator.clone(),
            operand: go(operand),
        },
        Value::Binary {
            operator,
            left,
            right,
        } => Value::Binary {
            operator: operator.clone(),
            left: go(left),
            right: go(right),
        },
        Value::Length { text } => Value::Length { text: go(text) },
        Value::Contains { text, part } => Value::Contains {
            text: go(text),
            part: go(part),
        },
        Value::Choice {
            condition,
            chosen,
            other,
        } => Value::Choice {
            condition: go(condition),
            chosen: go(chosen),
            other: go(other),
        },
        Value::Exists {
            variable,
            list,
            condition,
        } if variable != name => Value::Exists {
            variable: variable.clone(),
            list: list.clone(),
            condition: go(condition),
        },
        Value::ForAll {
            variable,
            list,
            condition,
        } if variable != name => Value::ForAll {
            variable: variable.clone(),
            list: list.clone(),
            condition: go(condition),
        },
        other => other.clone(),
    }
}

/// A branch with its lists unrolled: its values, and its updates as stores.
fn branch(caps: &Capacities, b: &Branch) -> Result<Branch, CartridgeError> {
    let mut out = b.clone();
    let u = |v: &Value| unroll(caps, v);
    out.condition = b.condition.as_ref().map(u);
    out.afterwards = b.afterwards.as_ref().map(u);
    for w in &mut out.writes {
        w.value = u(&w.value);
    }
    for c in &mut out.calls {
        c.arguments = c.arguments.iter().map(u).collect();
    }
    for (n, up) in b.updates.iter().enumerate() {
        if b.updates[..n].iter().any(|x| x.list == up.list) {
            return Err(unsupported(
                &b.transition,
                format!(
                    "changes the list {} twice in one event, which cannot be unrolled",
                    up.list
                ),
            ));
        }
        match &up.value {
            None => out.stores.push(Store {
                list: up.list.clone(),
                position: None,
                when: None,
                value: int(0),
            }),
            Some(v) => {
                let v = u(v);
                let n = caps.get(&up.list).copied().unwrap_or(0);
                for i in 0..n {
                    out.stores.push(Store {
                        list: up.list.clone(),
                        position: Some(i),
                        when: Some(binary(Operator::Eq, count(&up.list), int(i))),
                        value: v.clone(),
                    });
                }
                out.stores.push(Store {
                    list: up.list.clone(),
                    position: None,
                    when: None,
                    value: binary(Operator::Add, count(&up.list), int(1)),
                });
            }
        }
    }
    out.updates.clear();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> Box<Value> {
        Box::new(Value::Name {
            name: n.to_string(),
        })
    }

    /// `there is an a of the as such that (for each b of the bs, b is at
    /// most a plus limit)`: the inner loop reads the argument `limit`,
    /// then the outer element `a`; the outer loop reads only `limit`.
    #[test]
    fn loops_capture_arguments_then_enclosing_elements() {
        let inner = Value::ForAll {
            variable: "b".into(),
            list: "M.bs".into(),
            condition: Box::new(Value::Binary {
                operator: Operator::Le,
                left: name("b"),
                right: Box::new(Value::Binary {
                    operator: Operator::Add,
                    left: name("a"),
                    right: name("limit"),
                }),
            }),
        };
        let outer = Value::Exists {
            variable: "a".into(),
            list: "M.as".into(),
            condition: Box::new(inner),
        };
        let args = ["unused".to_string(), "limit".to_string()];
        let Value::Loop {
            fold,
            captured,
            condition: Some(c),
            ..
        } = loops(&outer, &args, &[])
        else {
            panic!("a loop")
        };
        assert_eq!(fold, Fold::Any);
        assert_eq!(captured, ["limit"]);
        let Value::Loop { fold, captured, .. } = *c else {
            panic!("an inner loop")
        };
        assert_eq!(fold, Fold::Every);
        assert_eq!(captured, ["limit", "a"]);
        // An element that shadows an argument is captured as the element.
        let shadow = Value::Exists {
            variable: "x".into(),
            list: "M.xs".into(),
            condition: name("limit"),
        };
        let Value::Loop { captured, .. } = loops(&shadow, &args, &["limit".to_string()]) else {
            panic!("a loop")
        };
        assert_eq!(captured, ["limit"]);
        // A sum captures nothing.
        let sum = loops(
            &Value::Total {
                list: "M.xs".into(),
            },
            &args,
            &[],
        );
        assert!(
            matches!(sum, Value::Loop { fold: Fold::Sum, ref captured, .. } if captured.is_empty())
        );
    }

    #[test]
    fn largest_unrolls_to_a_tournament_of_held_values() {
        let caps = [("C.readings".to_string(), 5_i64)].into_iter().collect();
        let v = unroll(
            &caps,
            &Value::Pick {
                list: "C.readings".into(),
                largest: true,
                empty: 10,
            },
        );
        // Five values, three rounds: the result grows as n², not 2ⁿ.
        let text = serde_json::to_string(&v).unwrap();
        assert!(!text.contains("Pick"), "{text}");
        assert!(text.contains("\"position\":4"), "{text}");
        assert!(text.matches("\"Ge\"").count() <= 25, "{text}");
    }
}
