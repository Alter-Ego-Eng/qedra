//! Intervals of integer values of procedures, for the loop invariants of
//! generated code: the same round-by-round run as the gate's `roundsBound`
//! (`lean/Qed/Gate/Ranges/Bounds.lean`), on the facts a printer has (the
//! ranges of fields and parameters). The gate has already proved the
//! values; these intervals only state them where a prover reads them.

use crate::procedure::{Operator, Value};

/// A closed interval of integers; empty when `lo > hi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Iv {
    pub lo: i64,
    pub hi: i64,
}

impl Iv {
    pub fn empty(self) -> bool {
        self.lo > self.hi
    }
    pub fn hull(self, o: Iv) -> Iv {
        Iv {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
        }
    }
    fn meet(self, o: Iv) -> Iv {
        Iv {
            lo: self.lo.max(o.lo),
            hi: self.hi.min(o.hi),
        }
    }
}

/// The interval of a leaf (a field, a parameter or a named element), when
/// known.
pub type Leaf<'l> = dyn Fn(&Value) -> Option<Iv> + 'l;

/// The interval of an integer value, when the facts bound it.
pub fn bound(v: &Value, leaf: &Leaf<'_>) -> Option<Iv> {
    let two = |l: &Value, r: &Value| Some((bound(l, leaf)?, bound(r, leaf)?));
    match v {
        Value::Constant { value } => Some(Iv {
            lo: *value,
            hi: *value,
        }),
        Value::Field { .. } | Value::Name { .. } => leaf(v),
        Value::Unary {
            operator: Operator::Neg,
            operand,
        } => bound(operand, leaf).and_then(|i| {
            Some(Iv {
                lo: i.hi.checked_neg()?,
                hi: i.lo.checked_neg()?,
            })
        }),
        Value::Binary {
            operator,
            left,
            right,
        } => {
            let (a, b) = two(left, right)?;
            match operator {
                Operator::Add => Some(Iv {
                    lo: a.lo.checked_add(b.lo)?,
                    hi: a.hi.checked_add(b.hi)?,
                }),
                Operator::Sub => Some(Iv {
                    lo: a.lo.checked_sub(b.hi)?,
                    hi: a.hi.checked_sub(b.lo)?,
                }),
                Operator::Mul => {
                    let ps = [
                        a.lo.checked_mul(b.lo)?,
                        a.lo.checked_mul(b.hi)?,
                        a.hi.checked_mul(b.lo)?,
                        a.hi.checked_mul(b.hi)?,
                    ];
                    Some(Iv {
                        lo: *ps.iter().min()?,
                        hi: *ps.iter().max()?,
                    })
                }
                _ => None,
            }
        }
        Value::Choice { chosen, other, .. } => Some(bound(chosen, leaf)?.hull(bound(other, leaf)?)),
        Value::Repeat {
            var,
            start,
            step,
            stop,
            rounds,
            ..
        } => self::rounds(var, bound(start, leaf)?, step, stop, *rounds, leaf).map(|r| r.result),
        _ => None,
    }
}

/// `var` narrowed by a condition being `holds`: comparisons of the variable
/// with a bounded value, through `and` (true) and `or` (false).
fn narrow(var: &str, c: &Value, holds: bool, s: Iv, leaf: &Leaf<'_>) -> Iv {
    let is_var = |x: &Value| matches!(x, Value::Name { name } if name == var);
    match c {
        Value::Binary {
            operator: Operator::And,
            left,
            right,
        } if holds => narrow(var, right, true, narrow(var, left, true, s, leaf), leaf),
        Value::Binary {
            operator: Operator::Or,
            left,
            right,
        } if !holds => narrow(var, right, false, narrow(var, left, false, s, leaf), leaf),
        Value::Binary {
            operator,
            left,
            right,
        } => {
            // `var op e`, or `e op var` flipped.
            let (op, e) = if is_var(left) {
                (operator.clone(), right.as_ref())
            } else if is_var(right) {
                let flipped = match operator {
                    Operator::Lt => Operator::Gt,
                    Operator::Le => Operator::Ge,
                    Operator::Gt => Operator::Lt,
                    Operator::Ge => Operator::Le,
                    o => o.clone(),
                };
                (flipped, left.as_ref())
            } else {
                return s;
            };
            let op = if holds {
                op
            } else {
                match op {
                    Operator::Lt => Operator::Ge,
                    Operator::Le => Operator::Gt,
                    Operator::Gt => Operator::Le,
                    Operator::Ge => Operator::Lt,
                    Operator::Eq => Operator::Ne,
                    Operator::Ne => Operator::Eq,
                    _ => return s,
                }
            };
            let Some(k) = bound(e, leaf) else {
                return s;
            };
            let full = Iv {
                lo: i64::MIN,
                hi: i64::MAX,
            };
            s.meet(match op {
                Operator::Lt => Iv {
                    hi: k.hi.saturating_sub(1),
                    ..full
                },
                Operator::Le => Iv { hi: k.hi, ..full },
                Operator::Gt => Iv {
                    lo: k.lo.saturating_add(1),
                    ..full
                },
                Operator::Ge => Iv { lo: k.lo, ..full },
                Operator::Eq => k,
                _ => full,
            })
        }
        _ => s,
    }
}

/// The intervals of a value computed in rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rounds {
    /// Every value the variable takes at the start of a round.
    pub variable: Iv,
    /// The value after the rounds.
    pub result: Iv,
    /// Whether the rounds end before the maximum: no value is left to step.
    pub ends: bool,
    /// The variable's interval where the stop condition holds.
    pub at_stop: Iv,
}

/// Run the rounds on intervals: each round, the values the stop condition
/// keeps, and the steps of the others; the rounds end when none is left.
pub fn rounds(
    var: &str,
    start: Iv,
    step: &Value,
    stop: &Value,
    n: i64,
    leaf: &Leaf<'_>,
) -> Option<Rounds> {
    let mut s = start;
    let mut variable = start;
    let mut result: Option<Iv> = None;
    let keep = |acc: Option<Iv>, i: Iv| {
        if i.empty() {
            acc
        } else {
            Some(acc.map_or(i, |a| a.hull(i)))
        }
    };
    for _ in 0..n {
        let t = narrow(var, stop, true, s, leaf);
        let f = narrow(var, stop, false, s, leaf);
        result = keep(result, t);
        if f.empty() {
            return Some(Rounds {
                variable,
                result: result.unwrap_or(t),
                ends: true,
                at_stop: narrow(var, stop, true, variable, leaf),
            });
        }
        let inner = |x: &Value| match x {
            Value::Name { name } if name == var => Some(f),
            _ => leaf(x),
        };
        s = bound(step, &inner)?;
        variable = variable.hull(s);
    }
    Some(Rounds {
        variable,
        result: keep(result, s).unwrap_or(s),
        ends: false,
        at_stop: narrow(var, stop, true, variable, leaf),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> Box<Value> {
        Box::new(Value::Name { name: n.into() })
    }
    fn num(v: i64) -> Box<Value> {
        Box::new(Value::Constant { value: v })
    }

    #[test]
    fn a_remainder_ends_within_its_rounds() {
        let step = Value::Binary {
            operator: Operator::Sub,
            left: name("x"),
            right: num(7),
        };
        let stop = Value::Binary {
            operator: Operator::Lt,
            left: name("x"),
            right: num(7),
        };
        let leaf = |_: &Value| None;
        let r = rounds("x", Iv { lo: 0, hi: 1000 }, &step, &stop, 150, &leaf).unwrap();
        assert_eq!(r.result, Iv { lo: 0, hi: 6 });
        assert_eq!(r.variable, Iv { lo: 0, hi: 1000 });
        assert!(r.ends);
        assert_eq!(r.at_stop, Iv { lo: 0, hi: 6 });
        // Too few rounds: what is left after 100 steps.
        let r = rounds("x", Iv { lo: 0, hi: 1000 }, &step, &stop, 100, &leaf).unwrap();
        assert_eq!(r.result, Iv { lo: 0, hi: 300 });
        assert!(!r.ends);
    }
}
