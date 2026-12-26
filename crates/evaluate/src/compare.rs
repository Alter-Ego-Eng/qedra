//! Comparisons of values that may be unknown.

use qed_model::ir::BinaryOp;

use crate::eval::Truth;
use crate::value::Val;

/// A known value as a text that only equal values have.
pub(crate) fn key(v: &Val<'_>) -> Option<String> {
    Some(match v {
        Val::Num(s, _) => format!("n{}", s.point()?.text()),
        Val::Bool(b) => format!("b{b}"),
        Val::Text(t) => format!("t{t}"),
        Val::Time(t) => format!("m{t}"),
        Val::Literal(l) => format!("l{l}"),
        Val::Object(o) => format!("o{o}"),
        _ => return None,
    })
}

fn maybe(a: &Val<'_>, b: &Val<'_>) -> Truth {
    Truth::Maybe(a.why().and(&b.why()))
}

/// Whether two values are the same. Nothing is the same as nothing only.
pub(crate) fn equal(a: &Val<'_>, b: &Val<'_>) -> Truth {
    match (a, b) {
        (Val::Absent, Val::Absent) => Truth::Yes,
        (Val::Unknown { absent, .. }, Val::Absent) | (Val::Absent, Val::Unknown { absent, .. })
            if !absent =>
        {
            Truth::No
        }
        (Val::Unknown { .. }, _) | (_, Val::Unknown { .. }) => maybe(a, b),
        (Val::Num(x, _), Val::Num(y, _)) => {
            if x.hi < y.lo || y.hi < x.lo {
                Truth::No
            } else if let (Some(x), Some(y)) = (x.point(), y.point()) {
                Truth::of(x == y)
            } else {
                maybe(a, b)
            }
        }
        (Val::Bool(a), Val::Bool(b)) => Truth::of(a == b),
        (Val::Text(a), Val::Text(b)) | (Val::Time(a), Val::Time(b)) => Truth::of(a == b),
        (Val::Literal(a), Val::Literal(b)) => Truth::of(a == b),
        (Val::Object(a), Val::Object(b)) => Truth::of(a == b),
        _ => Truth::No,
    }
}

/// A comparison. With a value that is absent none holds, `is not equal to`
/// included; with one that may be absent, none is sure to.
pub(crate) fn compare(op: &BinaryOp, a: &Val<'_>, b: &Val<'_>) -> Truth {
    if matches!(a, Val::Absent) || matches!(b, Val::Absent) {
        return Truth::No;
    }
    match op {
        BinaryOp::Eq => return equal(a, b),
        BinaryOp::Ne => {
            let same = equal(a, b);
            let may = |v: &Val<'_>| matches!(v, Val::Unknown { absent: true, .. });
            return match same.not() {
                Truth::Yes if may(a) || may(b) => maybe(a, b),
                truth => truth,
            };
        }
        _ => {}
    }
    // `a` below `b`, `a` at most `b`, and the two turned round.
    let (a, b, strict) = match op {
        BinaryOp::Lt | BinaryOp::Earlier => (a, b, true),
        BinaryOp::Le => (a, b, false),
        BinaryOp::Gt | BinaryOp::Later => (b, a, true),
        _ => (b, a, false),
    };
    match (a, b) {
        (Val::Num(x, _), Val::Num(y, _)) => {
            let (yes, no) = if strict {
                (x.hi < y.lo, x.lo >= y.hi)
            } else {
                (x.hi <= y.lo, x.lo > y.hi)
            };
            match (yes, no) {
                // Two numbers without bounds say nothing.
                (true, true) | (false, false) => maybe(a, b),
                (yes, _) => Truth::of(yes),
            }
        }
        (Val::Time(x), Val::Time(y)) => Truth::of(if strict { x < y } else { x <= y }),
        _ => maybe(a, b),
    }
}
