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
//!
//! In a machine with states inside others (step 42a) each state that holds
//! others and has timed transitions keeps a time of its own (`time in
//! Running`), set to 0 when it is entered; the states that hold none share
//! `time in state`. `time passes` counts them all, for the innermost state
//! whose time has come first; [`crate::nested`] makes the machine flat after.

use crate::ir::{
    Assignment, AttrKind, Attribute, BinaryOp, Event, Expr, Model, Multiplicity, Parameter,
    PrimType, Range, StateAction, StateMachine, StepValue, Transition, TypeRef, UnaryOp,
};
use crate::tuml::names::{TICK, Way, last_segment, transition_id};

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

/// An attribute that counts milliseconds, at most `most` of them.
fn count(id: &str, name: &str, most: i64, description: &str) -> Attribute {
    Attribute {
        default_length: false,
        named_kind: None,
        creator: false,
        sensitivity: None,
        minimum_length: None,
        format: None,
        synonyms: Vec::new(),
        unit: None,
        decimals: None,
        id: id.to_string(),
        name: name.to_string(),
        kind: AttrKind::Value,
        r#type: int(),
        multiplicity: Multiplicity {
            lower: 1,
            upper: Some(1),
        },
        range: Some(Range::whole(0, most)),
        initial: Some(Expr::IntLit { value: 0 }),
        description: Some(description.to_string()),
        length: None,
    }
}

/// `time passes with elapsed (integer from 1 to LONGEST)`.
fn tick(longest: i64) -> Event {
    Event {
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
    }
}

/// The time spent in a state, or in the innermost states: its counter and
/// the longest delay it is waited for.
struct Clock {
    /// The state that holds others whose time it is; none for the innermost.
    of: Option<String>,
    counter: String,
    longest: i64,
}

impl Clock {
    fn now(&self) -> Expr {
        let attr = self.counter.clone();
        Expr::AttrRef { attr }
    }

    /// The counter plus the time elapsed.
    fn sum(&self) -> Expr {
        let name = ELAPSED.to_string();
        bin(BinaryOp::Add, self.now(), Expr::ParamRef { name })
    }

    fn set(&self, value: Expr) -> Assignment {
        Assignment {
            target: self.counter.clone(),
            value,
        }
    }

    /// It counts, until its longest delay is reached.
    fn counts(&self) -> Assignment {
        let longest = Expr::IntLit {
            value: self.longest,
        };
        self.set(Expr::Choice {
            condition: Box::new(bin(BinaryOp::Lt, self.now(), longest)),
            chosen: Box::new(self.sum()),
            other: Box::new(self.now()),
        })
    }
}

/// The timed transitions of a machine with states inside others: each clock
/// is set to 0 where its state is entered, and counts in `time passes`,
/// which the innermost state whose time has come takes.
fn nested(class: &str, attrs: &mut Vec<Attribute>, sm: &mut StateMachine, longest: i64) {
    let holds: Vec<String> = sm.states.iter().filter_map(|s| s.parent.clone()).collect();
    let mut clocks: Vec<Clock> = Vec::new();
    for t in sm.transitions.iter() {
        let Some(after) = t.after else { continue };
        let of = holds.contains(&t.source).then(|| t.source.clone());
        match clocks.iter_mut().find(|c| c.of == of) {
            Some(c) => c.longest = c.longest.max(after),
            None => {
                let name = match &of {
                    Some(s) => format!("timeIn{}", last_segment(s)),
                    None => COUNTER.to_string(),
                };
                clocks.push(Clock {
                    counter: format!("{class}.{name}"),
                    of,
                    longest: after,
                });
            }
        }
    }
    for c in &clocks {
        let place = c.of.as_deref().map_or("the current state", last_segment);
        attrs.push(count(
            &c.counter,
            last_segment(&c.counter),
            c.longest + longest,
            &format!("The milliseconds spent in {place}; counting stops at the longest delay of a timed transition."),
        ));
    }
    let clock = |s: &str| {
        let of = holds.iter().any(|h| h == s).then_some(s);
        clocks.iter().find(|c| c.of.as_deref() == of)
    };
    let machine = sm.clone();
    let around = |s: &str| {
        let mut out: Vec<String> = Vec::new();
        let mut next = Some(s.to_string());
        while let Some(id) = next.filter(|_| out.len() <= machine.states.len()) {
            next = machine
                .states
                .iter()
                .find(|x| x.id == id)
                .and_then(|x| x.parent.clone());
            out.push(id);
        }
        out
    };
    for s in &mut sm.states {
        if let Some(c) = clock(&s.id) {
            let entry = s.entry.get_or_insert_with(|| StateAction {
                effect: Vec::new(),
                updates: Vec::new(),
                description: None,
            });
            entry.effect.push(c.set(Expr::IntLit { value: 0 }));
        }
    }
    let event = tick(longest);
    // Each timed transition: its delay reached and its condition, then not
    // an earlier one's (by delay, then as written) from the same state.
    let mut due: Vec<(String, Expr)> = Vec::new();
    let mut timed: Vec<usize> = (0..sm.transitions.len())
        .filter(|k| sm.transitions[*k].after.is_some())
        .collect();
    timed.sort_by_key(|k| sm.transitions[*k].after);
    let of = |due: &[(String, Expr)], s: &str| -> Vec<Expr> {
        let own = due.iter().filter(|d| d.0 == s);
        own.map(|d| d.1.clone()).collect()
    };
    for k in timed {
        let t = &mut sm.transitions[k];
        let (Some(value), Some(c)) = (t.after.take(), clock(&t.source)) else {
            continue;
        };
        let mut parts = vec![bin(BinaryOp::Ge, c.sum(), Expr::IntLit { value })];
        parts.extend(t.guard.take());
        let own = all(parts).expect("one part at least");
        let earlier = any(of(&due, &t.source)).map(not);
        t.guard = all(std::iter::once(own.clone()).chain(earlier).collect());
        t.event = event.clone();
        // The states around it may go on: their time counts.
        for s in around(&t.source).iter().skip(1) {
            let c = clocks.iter().find(|c| c.of.as_ref() == Some(s));
            t.effect.extend(c.map(Clock::counts));
        }
        due.push((t.source.clone(), own));
    }
    // Where no time has come, those of the state and of the states inside
    // it count.
    for s in machine
        .states
        .iter()
        .filter(|s| s.parent.is_none() && !s.r#final)
    {
        let inside = |x: &str| around(x).contains(&s.id);
        let counts = |c: &&Clock| match &c.of {
            Some(x) => inside(x),
            None => machine
                .transitions
                .iter()
                .any(|t| t.after.is_some() && !holds.contains(&t.source) && inside(&t.source)),
        };
        let way = Way {
            stays: true,
            ..Way::default()
        };
        sm.transitions.push(Transition {
            id: transition_id(&sm.id, &s.name, &s.name, TICK, way),
            source: s.id.clone(),
            target: s.id.clone(),
            event: event.clone(),
            guard: any(of(&due, &s.id)).map(not),
            effect: clocks.iter().filter(counts).map(Clock::counts).collect(),
            updates: Vec::new(),
            calls: Vec::new(),
            afterwards: None,
            after: None,
            description: None,
            stays: true,
            completion: false,
        });
    }
}

/// The model with its timed transitions lowered. A model without them is
/// returned unchanged.
pub fn lower(model: &Model) -> Model {
    let mut m = model.clone();
    // `after 30 seconds` in a scenario: that much time passes, at once.
    for step in m.scenarios.iter_mut().flat_map(|s| &mut s.steps) {
        if let Some(value) = step.after.take() {
            step.event = TICK.to_string();
            step.args = vec![StepValue {
                name: ELAPSED.to_string(),
                value: Expr::IntLit { value },
            }];
        }
    }
    for c in &mut m.classes {
        let Some(sm) = &mut c.statemachine else {
            continue;
        };
        let Some(longest) = sm.transitions.iter().filter_map(|t| t.after).max() else {
            continue;
        };
        if crate::nested::is_nested(sm) {
            nested(&c.name, &mut c.attrs, sm, longest);
            continue;
        }
        let counter = format!("{}.{COUNTER}", c.name);
        c.attrs.push(count(
            &counter,
            COUNTER,
            2 * longest,
            "The milliseconds spent in the current state; counting stops at the longest delay of a timed transition.",
        ));
        let tick = tick(longest);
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
                id: transition_id(&sm.id, &st.name, &st.name, TICK, Way::default()),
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
                stays: false,
                completion: false,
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
