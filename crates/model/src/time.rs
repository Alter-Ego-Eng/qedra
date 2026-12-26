//! Time in state machines (`after 30 seconds, Alarmed becomes Idle`): a
//! model-to-model lowering into constructs every layer already reads, so the
//! gate checks, the generators emit and the conformance tests exercise timed
//! behaviour without knowing about time.
//!
//! A class whose state machine has timed transitions gets:
//! - an attribute `time in state`, from 0 to twice the longest delay,
//!   initially 0, set to 0 by every transition (entering a state, again or
//!   not, restarts its time);
//! - the event `time passes with elapsed (integer from 1 to the longest
//!   delay)`,
//!   which the application sends from its clock, in milliseconds.
//!
//! In each state, `time passes` takes the first timed transition, by delay then as
//! written, whose delay `time in state plus elapsed` has reached and whose
//! condition holds; when none is taken, the state's `time passes` only counts, and
//! stops counting once the longest delay is reached (every delay is then
//! reached, and the counter stays within its range: a fact the gate's range
//! analysis uses, on the counter alone). Delays are at most 100 hours, so
//! the sums stay far within 32 bits. A state without timed transitions
//! accepts `time passes` and does nothing. A timed transition keeps its identifier,
//! so the gate's findings point at the line written.

use crate::ir::{
    AttrKind, Attribute, BinaryOp, Event, Expr, Model, Multiplicity, Parameter, PrimType, Range,
    Transition, TypeRef, UnaryOp,
};
use crate::tuml::names::{TICK, transition_id};

/// The IR name of the attribute that counts the milliseconds in the state.
pub const COUNTER: &str = "timeInState";
/// The parameter of `time passes`: the milliseconds since it was last sent.
pub const ELAPSED: &str = "elapsed";

fn int() -> TypeRef {
    TypeRef::PrimTypeRef {
        prim: PrimType::Int,
    }
}

fn bin(op: BinaryOp, lhs: Expr, rhs: Expr) -> Expr {
    Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

/// `a and b and …`, or `None` for no part.
fn all(parts: Vec<Expr>) -> Option<Expr> {
    parts.into_iter().reduce(|a, b| bin(BinaryOp::And, a, b))
}

/// `a or b or …`, or `None` for no part.
fn any(parts: Vec<Expr>) -> Option<Expr> {
    parts.into_iter().reduce(|a, b| bin(BinaryOp::Or, a, b))
}

fn not(e: Expr) -> Expr {
    Expr::Unary {
        op: UnaryOp::Not,
        operand: Box::new(e),
    }
}

/// The model with its timed transitions lowered. A model without them is
/// returned unchanged.
pub fn lower(model: &Model) -> Model {
    let mut m = model.clone();
    for c in &mut m.classes {
        let Some(sm) = &mut c.statemachine else {
            continue;
        };
        let Some(longest) = sm.transitions.iter().filter_map(|t| t.after).max() else {
            continue;
        };
        let counter = format!("{}.{COUNTER}", c.name);
        c.attrs.push(Attribute { default_length: false, named_kind: None, creator: false, sensitivity: None, minimum_length: None, format: None,
            synonyms: Vec::new(),
            unit: None,
            decimals: None,
            id: counter.clone(),
            name: COUNTER.to_string(),
            kind: AttrKind::Value,
            r#type: int(),
            multiplicity: Multiplicity {
                lower: 1,
                upper: Some(1),
            },
            range: Some(Range::whole(0, 2 * longest)),
            initial: Some(Expr::IntLit { value: 0 }),
            description: Some(
                "The milliseconds spent in the current state; counting stops at the longest delay of a timed transition."
                    .to_string(),
            ),
            length: None,
        });
        let tick = Event {
            name: TICK.to_string(),
            params: vec![Parameter {
                default_length: false,
                named_kind: None,
                sensitivity: None,
                minimum_length: None,
                fewest: None,
                format: None,
                decimals: None,
                unit: None,
                name: ELAPSED.to_string(),
                r#type: int(),
                range: Some(Range::whole(1, longest)),
                length: None,
                capacity: None,
            }],
        };
        let reset = crate::ir::Assignment {
            target: counter.clone(),
            value: Expr::IntLit { value: 0 },
        };
        // time in state plus elapsed, read before the tick.
        let sum = bin(
            BinaryOp::Add,
            Expr::AttrRef {
                attr: counter.clone(),
            },
            Expr::ParamRef {
                name: ELAPSED.to_string(),
            },
        );
        // Each timed transition: its delay reached and its condition, then
        // not an earlier one's (by delay, then as written).
        let mut lowered: Vec<Transition> = Vec::new();
        let mut stays: Vec<Transition> = Vec::new();
        for st in &sm.states {
            if st.r#final {
                continue;
            }
            let mut timed: Vec<&Transition> = sm
                .transitions
                .iter()
                .filter(|t| t.source == st.id && t.after.is_some())
                .collect();
            timed.sort_by_key(|t| t.after);
            let mut earlier: Vec<Expr> = Vec::new();
            for t in &timed {
                let mut parts = vec![bin(
                    BinaryOp::Ge,
                    sum.clone(),
                    Expr::IntLit {
                        value: t.after.unwrap_or(0),
                    },
                )];
                parts.extend(t.guard.clone());
                let own = all(parts).expect("one part at least");
                let guard = all(std::iter::once(own.clone())
                    .chain(any(earlier.clone()).map(not))
                    .collect());
                earlier.push(own);
                let mut x = (*t).clone();
                x.event = tick.clone();
                x.after = None;
                x.guard = guard;
                x.effect.push(reset.clone());
                lowered.push(x);
            }
            // When no timed transition is taken: count, until the longest
            // delay is reached.
            let (guard, effect) = match any(earlier) {
                Some(taken) => (
                    Some(not(taken)),
                    vec![crate::ir::Assignment {
                        target: counter.clone(),
                        value: Expr::Choice {
                            condition: Box::new(bin(
                                BinaryOp::Lt,
                                Expr::AttrRef {
                                    attr: counter.clone(),
                                },
                                Expr::IntLit { value: longest },
                            )),
                            chosen: Box::new(sum.clone()),
                            other: Box::new(Expr::AttrRef {
                                attr: counter.clone(),
                            }),
                        },
                    }],
                ),
                None => (None, Vec::new()),
            };
            stays.push(Transition {
                id: transition_id(&sm.id, &st.name, &st.name, TICK, None),
                source: st.id.clone(),
                target: st.id.clone(),
                event: tick.clone(),
                guard,
                effect,
                updates: Vec::new(),
                calls: Vec::new(),
                afterwards: None,
                after: None,
                description: None,
            });
        }
        // Event transitions restart the time; timed ones are replaced, in
        // place of the first of each state's.
        let mut out: Vec<Transition> = Vec::new();
        for t in &sm.transitions {
            if t.after.is_some() {
                if let Some(k) = lowered.iter().position(|x| x.id == t.id) {
                    out.push(lowered.remove(k));
                }
            } else {
                let mut x = t.clone();
                x.effect.push(reset.clone());
                out.push(x);
            }
        }
        out.extend(stays);
        sm.transitions = out;
    }
    m
}
