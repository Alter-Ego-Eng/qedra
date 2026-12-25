//! The range of an attribute or a parameter read from OCL: `x >= a and x
//! <= b`, or one comparison for a range with one bound.

use qed_model::ir::{Range, RangeSide};

use crate::syntax::X;

/// `x >= a and x <= b` on `x`, as a range; `>` and `<` exclude a bound,
/// and bounds with decimals keep the most written (`x > 0 and x <= 1.5`).
/// One comparison alone is a range with one bound (`x >= 0`).
pub(super) fn bounds(x: &X, on: &X) -> Option<Range> {
    let number = |v: &X| match v {
        X::Int(n) => Some((*n < 0, n.unsigned_abs().to_string())),
        X::Real(s) => Some((false, s.clone())),
        X::Neg(b) => match &**b {
            X::Int(n) => Some((true, n.to_string())),
            X::Real(s) => Some((true, s.clone())),
            _ => None,
        },
        _ => None,
    };
    let places = |s: &str| {
        s.split_once('.')
            .map_or(0, |(_, f)| f.trim_end_matches('0').len())
    };
    let count = |(negative, s): (bool, String), k: u32| {
        let v = qed_model::decimals::count(&s, k)?;
        Some(if negative { -v } else { v })
    };
    let X::Bin(op, a, b) = x else { return None };
    // One bound: `x >= 0`, `x > 0`, `x <= 1`, `x < 1`.
    if matches!(op.as_str(), ">=" | ">" | "<=" | "<") && **a == *on {
        let v = number(b)?;
        let k = places(&v.1) as u32;
        let n = count(v, k)?;
        let below = matches!(op.as_str(), "<=" | "<");
        return Some(Range {
            min: n,
            max: n,
            decimals: (k > 0).then_some(i64::from(k)),
            min_excluded: op == ">",
            max_excluded: op == "<",
            unbounded: Some(if below {
                RangeSide::Below
            } else {
                RangeSide::Above
            }),
        });
    }
    let (X::Bin(o1, l1, r1), X::Bin(o2, l2, r2)) = (&**a, &**b) else {
        return None;
    };
    let ops = matches!(o1.as_str(), ">=" | ">") && matches!(o2.as_str(), "<=" | "<");
    if op != "and" || !ops || **l1 != *on || **l2 != *on {
        return None;
    }
    let (lo, hi) = (number(r1)?, number(r2)?);
    let k = places(&lo.1).max(places(&hi.1)) as u32;
    Some(Range {
        min: count(lo, k)?,
        max: count(hi, k)?,
        decimals: (k > 0).then_some(i64::from(k)),
        min_excluded: o1 == ">",
        max_excluded: o2 == "<",
        unbounded: None,
    })
}
