//! What a comparison asks, read one way whichever side the bound is written
//! on: `the tread is at least 28` and `28 is at most the tread` are one. The
//! findings of rules on facts (`qed evaluate`) and what a change does to a
//! condition (`qed diff`) say it so.

use crate::ir::{BinaryOp, Expr};
use crate::library::Relation;

/// A comparison: a value measured, and the bound it is held to.
#[derive(Debug, Clone)]
pub struct Comparison<'a> {
    pub relation: Relation,
    pub measured: &'a Expr,
    pub bound: &'a Expr,
}

/// The comparison `e` is, or when not `wanted`, the one that says it does not
/// hold. What is measured is what an object gives, on the left if both do.
pub fn comparison(e: &Expr, wanted: bool) -> Option<Comparison<'_>> {
    let Expr::Binary { op, lhs, rhs } = e else {
        return None;
    };
    let relation = match op {
        BinaryOp::Eq => Relation::Equal,
        BinaryOp::Ne => Relation::Different,
        BinaryOp::Lt | BinaryOp::Earlier => Relation::Less,
        BinaryOp::Le => Relation::AtMost,
        BinaryOp::Gt | BinaryOp::Later => Relation::More,
        BinaryOp::Ge => Relation::AtLeast,
        _ => return None,
    };
    let relation = if wanted { relation } else { opposite(relation) };
    Some(if constant(lhs) && !constant(rhs) {
        Comparison {
            relation: turned(relation),
            measured: rhs,
            bound: lhs,
        }
    } else {
        Comparison {
            relation,
            measured: lhs,
            bound: rhs,
        }
    })
}

/// What holds when `r` does not.
pub fn opposite(r: Relation) -> Relation {
    match r {
        Relation::Equal => Relation::Different,
        Relation::Different => Relation::Equal,
        Relation::Less => Relation::AtLeast,
        Relation::AtMost => Relation::More,
        Relation::More => Relation::AtMost,
        Relation::AtLeast => Relation::Less,
    }
}

/// The relation read from the other side: `28 is less than the tread`.
fn turned(r: Relation) -> Relation {
    match r {
        Relation::Less => Relation::More,
        Relation::AtMost => Relation::AtLeast,
        Relation::More => Relation::Less,
        Relation::AtLeast => Relation::AtMost,
        same => same,
    }
}

/// Whether a value is written in the model, and reads nothing of an object.
fn constant(e: &Expr) -> bool {
    matches!(
        e,
        Expr::BoolLit { .. }
            | Expr::IntLit { .. }
            | Expr::DecimalLit { .. }
            | Expr::StringLit { .. }
            | Expr::EnumLit { .. }
            | Expr::Unary { .. }
            | Expr::Binary { .. }
            | Expr::Formula { .. }
            | Expr::Apply { .. }
            | Expr::Convert { .. }
            | Expr::Choice { .. }
            | Expr::PowerOfTwo { .. }
    ) && e.children().into_iter().all(constant)
}
