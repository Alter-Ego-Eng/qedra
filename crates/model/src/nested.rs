//! States inside other states, and what states do when they are entered and
//! left (step 42a): a model-to-model lowering into a flat machine, which the
//! gate's rules on each transition, the generators, the simulator and the
//! conformance tests read like any other.
//!
//! The meaning is that of OMG's *Precise Semantics of UML State Machines*
//! (PSSM), for one region: `docs/reference/state-machines.md` states it, and
//! `lean/Qed/Nested.lean` is the same lowering with the proof that the flat
//! machine does, on every event, what the nested one means.
//! `scripts/check-ir-agreement.sh` compares the two lowerings.
//!
//! - The states of the flat machine are the states that hold no others: the
//!   object is in the innermost state it is in, which has the name written.
//! - A transition from a state that holds others becomes one from each state
//!   inside it, refused where a transition further inside happens instead.
//! - What an event does in turn (leaving states from the inside out, the
//!   transition, entering states from the outside in, then what follows
//!   `when finished`) becomes one effect: each value is written in terms of
//!   the values before the event, those set earlier put in place of the
//!   attributes that later ones read.
//!
//! It is written in Rust, as the other lowerings of [`crate::lowering`] are,
//! rather than as a transformation: those walk the elements of a model and
//! make others from them, while this one carries values from one action to
//! the next through expressions of any shape.

use std::collections::BTreeMap;

use crate::ir::{
    Assignment, BinaryOp, Call, Class, Expr, ListUpdate, Model, State, StateAction, StateMachine,
    Transition, UnaryOp,
};
use crate::tuml::names::{Way, last_segment, move_words, trigger_words};

/// Whether a machine says anything a flat one cannot.
pub fn is_nested(sm: &StateMachine) -> bool {
    sm.states.iter().any(|s| {
        s.parent.is_some() || s.inner_initial.is_some() || s.entry.is_some() || s.exit.is_some()
    }) || sm.transitions.iter().any(|t| t.stays || t.completion)
}

/// States as the IR lists them: those of the machine itself, then those
/// inside each state listed before. The others keep their place at the end.
pub fn in_order(states: &mut Vec<State>) {
    if states.iter().all(|s| s.parent.is_none()) {
        return;
    }
    let mut rest = std::mem::take(states);
    let mut around: Option<String> = None;
    let mut next = 0;
    loop {
        let (now, later): (Vec<State>, Vec<State>) =
            rest.into_iter().partition(|s| s.parent == around);
        states.extend(now);
        rest = later;
        let Some(s) = states.get(next) else { break };
        around = Some(s.id.clone());
        next += 1;
    }
    states.extend(rest);
}

/// The model with every machine flat. A model without nested machines is
/// returned as it is.
pub fn flatten(model: &Model) -> Model {
    let mut m = model.clone();
    for c in &mut m.classes {
        if let Some(sm) = c.statemachine.clone().filter(is_nested) {
            let nest = Nest { sm: &sm };
            let flat = nest.flat();
            entered(c, &nest.start());
            for r in &mut m.requirements {
                let ids = r.satisfied_by.iter();
                r.satisfied_by = ids.flat_map(|id| nest.stands_for(&flat, id)).collect();
            }
            for s in m.scenarios.iter_mut().flat_map(|s| &mut s.steps) {
                let ids = s.states.iter();
                s.states = ids.flat_map(|id| nest.stands_for(&flat, id)).collect();
            }
            c.statemachine = Some(flat);
        }
    }
    m
}

/// The machine as an object goes through it: flat.
pub fn flat(sm: &StateMachine) -> StateMachine {
    if is_nested(sm) {
        Nest { sm }.flat()
    } else {
        sm.clone()
    }
}

/// The model as written with every machine flat, for the exports that read
/// models before the other lowerings: values set by one action are put into
/// the derived values that later ones read, so these are expanded first.
pub fn flat_as_written(model: &Model) -> Model {
    let machines = |c: &Class| c.statemachine.as_ref().is_some_and(is_nested);
    if model.classes.iter().any(machines) {
        flatten(&crate::derived::expand(model))
    } else {
        model.clone()
    }
}

/// The written transition a transition of the flat machine comes from, and
/// where the object is then: `Pump.Therapy[Running->Alarmed on occlusion] in
/// Priming` gives the part up to `]`, and what follows.
pub fn written(id: &str) -> (&str, &str) {
    match id.find(']') {
        Some(k) => id.split_at(k + 1),
        None => (id, ""),
    }
}

/// `a and b and …`, or `None` for no part.
fn all(parts: Vec<Expr>) -> Option<Expr> {
    joined(BinaryOp::And, parts)
}

/// `not (a or b or …)`, or `None` for no part.
fn none_of(parts: Vec<Expr>) -> Option<Expr> {
    joined(BinaryOp::Or, parts).map(|e| Expr::Unary {
        op: UnaryOp::Not,
        operand: Box::new(e),
    })
}

fn joined(op: BinaryOp, parts: Vec<Expr>) -> Option<Expr> {
    parts.into_iter().reduce(|a, b| Expr::Binary {
        op: op.clone(),
        lhs: Box::new(a),
        rhs: Box::new(b),
    })
}

/// What an event has done so far: the value of each attribute set, read
/// before the event, then the changes of lists and the calls, in turn.
#[derive(Clone, Default)]
struct Done {
    values: Vec<Assignment>,
    updates: Vec<ListUpdate>,
    calls: Vec<Call>,
}

impl Done {
    /// The value `e` has now, read before the event.
    fn read(&self, e: &Expr) -> Expr {
        let mut e = e.clone();
        self.put(&mut e);
        e
    }

    fn put(&self, e: &mut Expr) {
        if let Expr::AttrRef { attr } = e {
            if let Some(a) = self.values.iter().find(|a| a.target == *attr) {
                *e = a.value.clone();
            }
            return;
        }
        for c in crate::expr::children_mut(e) {
            self.put(c);
        }
    }

    /// One action: its values are all read before any is set.
    fn then(&mut self, act: &Act) {
        let Act {
            effect,
            updates,
            calls,
        } = act;
        let values: Vec<Expr> = effect.iter().map(|a| self.read(&a.value)).collect();
        for u in *updates {
            self.updates.push(ListUpdate {
                target: u.target.clone(),
                op: u.op.clone(),
                value: u.value.as_ref().map(|v| self.read(v)),
            });
        }
        for c in *calls {
            self.calls.push(Call {
                args: c.args.iter().map(|a| self.read(a)).collect(),
                ..c.clone()
            });
        }
        for (a, value) in effect.iter().zip(values) {
            match self.values.iter_mut().find(|x| x.target == a.target) {
                Some(x) => x.value = value,
                None => self.values.push(Assignment {
                    target: a.target.clone(),
                    value,
                }),
            }
        }
    }
}

/// What a state does when it is entered or left, or what a transition does.
#[derive(Clone, Copy)]
struct Act<'a> {
    effect: &'a [Assignment],
    updates: &'a [ListUpdate],
    calls: &'a [Call],
}

impl<'a> Act<'a> {
    fn of(a: &'a StateAction) -> Self {
        Act {
            effect: &a.effect,
            updates: &a.updates,
            calls: &[],
        }
    }
}

/// A transition on its way: what it has done, where it is, and what it takes.
#[derive(Clone)]
struct Chain {
    done: Done,
    at: String,
    conditions: Vec<Expr>,
    afterwards: Vec<Expr>,
    /// What tells it from the others made from the same transition.
    id: String,
    words: String,
}

struct Nest<'a> {
    sm: &'a StateMachine,
}

impl<'a> Nest<'a> {
    fn state(&self, id: &str) -> Option<&'a State> {
        self.sm.states.iter().find(|s| s.id == id)
    }

    /// A state and those around it, from the inside out.
    fn path(&self, id: &str) -> Vec<&'a State> {
        let mut out: Vec<&State> = Vec::new();
        let mut next = self.state(id);
        while let Some(s) = next {
            if out.len() > self.sm.states.len() {
                break;
            }
            out.push(s);
            next = s.parent.as_deref().and_then(|p| self.state(p));
        }
        out
    }

    /// The states entered with `id`, from the outside in, itself first.
    fn down(&self, id: &str) -> Vec<&'a State> {
        let mut out: Vec<&State> = Vec::new();
        let mut next = self.state(id);
        while let Some(s) = next {
            if out.len() > self.sm.states.len() {
                break;
            }
            out.push(s);
            next = s.inner_initial.as_deref().and_then(|p| self.state(p));
        }
        out
    }

    /// What `t` does to an object that is in `at`, one action after the
    /// other, and where it is then: it leaves states from the inside out,
    /// does what it says, and enters states from the outside in.
    fn acts(&self, at: &str, t: &'a Transition) -> (Vec<Act<'a>>, String) {
        let own = Act {
            effect: &t.effect,
            updates: &t.updates,
            calls: &t.calls,
        };
        if t.stays && t.source == t.target {
            return (vec![own], at.to_string());
        }
        let to = self.path(&t.target);
        // The innermost state that is neither left nor entered: the source
        // when it stays, otherwise the closest one around both ends.
        let kept: Option<&str> = if t.stays {
            Some(&t.source)
        } else {
            let around = self.path(&t.source);
            let mut around = around.iter().skip(1);
            around
                .find(|s| to.iter().skip(1).any(|x| x.id == s.id))
                .map(|s| s.id.as_str())
        };
        let beyond = |s: &&'a State| Some(s.id.as_str()) != kept;
        let left = self.path(at).into_iter().take_while(beyond);
        let mut acts: Vec<Act> = left.filter_map(|s| s.exit.as_ref()).map(Act::of).collect();
        acts.push(own);
        let mut entered: Vec<&State> = to.into_iter().take_while(beyond).collect();
        entered.reverse();
        entered.extend(self.down(&t.target).into_iter().skip(1));
        acts.extend(entered.iter().filter_map(|s| s.entry.as_ref()).map(Act::of));
        let goal = entered.last().map_or(&t.target, |s| &s.id);
        (acts, goal.clone())
    }

    /// The transitions `when finished` that may follow when `at` is entered:
    /// its own, or, when it is a final state, those of the state it is in.
    fn follow(&self, at: &str) -> Vec<&'a Transition> {
        let around = self
            .state(at)
            .filter(|s| s.r#final)
            .and_then(|s| s.parent.as_deref());
        self.sm
            .transitions
            .iter()
            .filter(|t| t.completion && (t.source == at || Some(t.source.as_str()) == around))
            .collect()
    }

    /// The states an object may be in between two events: those that hold no
    /// others and are not left at once.
    fn kept(&self) -> Vec<&'a State> {
        let passed = |s: &State| self.follow(&s.id).iter().any(|t| t.guard.is_none());
        let states = self.sm.states.iter();
        states
            .filter(|s| s.inner_initial.is_none() && !passed(s))
            .collect()
    }

    /// What an object in `at` does on the event of `t`, one way for each
    /// chain of transitions `when finished` that may follow.
    fn ways(&self, t: &'a Transition, at: &State) -> Vec<Chain> {
        let mut inner = Vec::new();
        for s in self.path(&at.id).iter().take_while(|s| s.id != t.source) {
            let on =
                |u: &&Transition| !u.completion && u.source == s.id && u.event.name == t.event.name;
            for u in self.sm.transitions.iter().filter(on) {
                match &u.guard {
                    None => return Vec::new(),
                    Some(g) => inner.push(g.clone()),
                }
            }
        }
        let (acts, end) = self.acts(&at.id, t);
        let mut done = Done::default();
        acts.iter().for_each(|a| done.then(a));
        let conditions = t.guard.iter().cloned().chain(none_of(inner)).collect();
        let told = format!(
            "\"{}, {}\"",
            trigger_words(&t.event.name, Way::of(t)),
            moves(t)
        );
        let (id, words) = if at.id == t.source {
            (t.id.clone(), told)
        } else {
            (
                format!("{} in {}", t.id, at.name),
                format!("{told}, in {}", at.name),
            )
        };
        let mut out = Vec::new();
        let first = Chain {
            done,
            at: end,
            conditions,
            afterwards: t.afterwards.iter().cloned().collect(),
            id,
            words,
        };
        self.finish(first, self.sm.states.len(), &mut out);
        out
    }

    /// The ways that go on from `w`, `more` transitions at most.
    fn finish(&self, w: Chain, more: usize, out: &mut Vec<Chain>) {
        let next = if more == 0 {
            Vec::new()
        } else {
            self.follow(&w.at)
        };
        let guards: Option<Vec<Expr>> = next
            .iter()
            .map(|t| t.guard.as_ref().map(|g| w.done.read(g)))
            .collect();
        // Where no condition holds, the object rests: first, as what an
        // event does by itself comes before what may follow.
        if let Some(guards) = guards {
            let mut rest = w.clone();
            rest.conditions.extend(none_of(guards));
            out.push(rest);
        }
        for t in next {
            let mut x = w.clone();
            if let Some(g) = &t.guard {
                x.conditions.push(w.done.read(g));
            }
            let (acts, goal) = self.acts(&w.at, t);
            acts.iter().for_each(|a| x.done.then(a));
            x.at = goal;
            x.afterwards.extend(t.afterwards.clone());
            x.id = format!("{}, then {}", x.id, moves(t));
            x.words = format!("{}, then {}", x.words, moves(t));
            self.finish(x, more - 1, out);
        }
    }

    fn flat(&self) -> StateMachine {
        let kept = self.kept();
        let mut transitions = Vec::new();
        for t in self.sm.transitions.iter().filter(|t| !t.completion) {
            for s in &kept {
                if !self.path(&s.id).iter().any(|p| p.id == t.source) {
                    continue;
                }
                for w in self.ways(t, s) {
                    let plain = w.id == t.id;
                    transitions.push(Transition {
                        source: s.id.clone(),
                        target: w.at,
                        guard: all(w.conditions),
                        effect: w.done.values,
                        updates: w.done.updates,
                        calls: w.done.calls,
                        afterwards: all(w.afterwards),
                        description: if plain {
                            t.description.clone()
                        } else {
                            Some(noted(&t.description, &format!("{}.", w.words)))
                        },
                        id: w.id,
                        stays: false,
                        completion: false,
                        event: t.event.clone(),
                        after: t.after,
                    });
                }
            }
        }
        let states = kept
            .into_iter()
            .map(|s| {
                let around: Vec<String> = self
                    .path(&s.id)
                    .iter()
                    .skip(1)
                    .map(|p| format!("inside {}", p.name))
                    .collect();
                // The end, unless an event leaves it or a state around it.
                let left = |p: &&State| {
                    let from = |t: &Transition| !t.completion && t.source == p.id;
                    self.sm.transitions.iter().any(from)
                };
                State {
                    r#final: s.r#final && !self.path(&s.id).iter().any(left),
                    description: if around.is_empty() {
                        s.description.clone()
                    } else {
                        let place = around.join(", ");
                        Some(noted(&s.description, &format!("I{}.", &place[1..])))
                    },
                    parent: None,
                    inner_initial: None,
                    entry: None,
                    exit: None,
                    ..s.clone()
                }
            })
            .collect();
        let initial = self.down(&self.sm.initial);
        StateMachine {
            initial: initial
                .last()
                .map_or_else(|| self.sm.initial.clone(), |s| s.id.clone()),
            states,
            transitions,
            ..self.sm.clone()
        }
    }

    /// What an element of this machine that a requirement names is in the
    /// flat one: the states inside a state, the transitions made from one.
    fn stands_for(&self, flat: &StateMachine, id: &str) -> Vec<String> {
        if self.state(id).is_some() {
            let inside = |s: &&State| self.path(&s.id).iter().any(|p| p.id == id);
            return flat
                .states
                .iter()
                .filter(inside)
                .map(|s| s.id.clone())
                .collect();
        }
        let Some(t) = self.sm.transitions.iter().find(|t| t.id == id) else {
            return vec![id.to_string()];
        };
        let made = |f: &&Transition| {
            let mut parts = f.id.split(", then ");
            let first = parts.next().unwrap_or("");
            if t.completion {
                parts.any(|p| p == moves(t))
            } else {
                written(first).0 == t.id
            }
        };
        let all = flat.transitions.iter().filter(made);
        all.map(|f| f.id.clone()).collect()
    }

    /// What entering the states a new object starts in does.
    fn start(&self) -> Done {
        let mut done = Done::default();
        for s in self.down(&self.sm.initial) {
            if let Some(a) = &s.entry {
                done.then(&Act::of(a));
            }
        }
        done
    }

    /// The parts of the flat machine's effects, for those of `t` and what
    /// follows it: counted without writing them, no further than `most`.
    fn parts(&self, sizes: &Sizes, at: &str, t: &'a Transition, more: usize, most: u64) -> u64 {
        let (acts, goal) = self.acts(at, t);
        let mut sizes = sizes.clone();
        acts.iter().for_each(|a| sizes.then(a));
        let mut all = sizes.of.values().fold(1, |a, b| b.saturating_add(a));
        if more > 0 {
            for u in self.follow(&goal) {
                if all > most {
                    break;
                }
                all = all.saturating_add(self.parts(
                    &sizes,
                    &goal,
                    u,
                    more - 1,
                    most - all.min(most),
                ));
            }
        }
        all
    }
}

/// How large the values set so far are, in parts.
#[derive(Clone, Default)]
struct Sizes {
    of: BTreeMap<String, u64>,
}

impl Sizes {
    fn read(&self, e: &Expr) -> u64 {
        if let Expr::AttrRef { attr } = e {
            return self.of.get(attr).copied().unwrap_or(1);
        }
        let parts = crate::expr::children(e).into_iter().map(|c| self.read(c));
        parts.fold(1, u64::saturating_add)
    }

    fn then(&mut self, act: &Act) {
        let sizes: Vec<u64> = act.effect.iter().map(|a| self.read(&a.value)).collect();
        for (a, n) in act.effect.iter().zip(sizes) {
            self.of.insert(a.target.clone(), n);
        }
    }
}

/// How many parts the effects of the flat machines have, counted no further
/// than some more than `most`: a value that each of many actions reads
/// twice doubles with each (step 60a).
pub fn growth(model: &Model, most: u64) -> u64 {
    let mut all: u64 = 0;
    for sm in model.classes.iter().filter_map(|c| c.statemachine.as_ref()) {
        if !is_nested(sm) {
            continue;
        }
        let nest = Nest { sm };
        let kept = nest.kept();
        for t in sm.transitions.iter().filter(|t| !t.completion) {
            for s in &kept {
                if all > most {
                    return all;
                }
                if nest.path(&s.id).iter().any(|p| p.id == t.source) {
                    let more = sm.states.len();
                    let n = nest.parts(&Sizes::default(), &s.id, t, more, most - all);
                    all = all.saturating_add(n);
                }
            }
        }
    }
    all
}

fn moves(t: &Transition) -> String {
    move_words(last_segment(&t.source), last_segment(&t.target), Way::of(t))
}

/// A description with a line after it.
fn noted(description: &Option<String>, note: &str) -> String {
    match description {
        Some(d) => format!("{d}\n{note}"),
        None => note.to_string(),
    }
}

/// A new object has done what entering its first states does: its
/// attributes start at the values set there (the gate refuses what is not
/// known beforehand, rule `SM.Entered`).
fn entered(c: &mut Class, start: &Done) {
    let mut first = Done::default();
    for a in &c.attrs {
        first
            .values
            .extend(a.initial.clone().map(|value| Assignment {
                target: a.id.clone(),
                value,
            }));
    }
    for a in &start.values {
        if let Some(x) = c.attrs.iter_mut().find(|x| x.id == a.target) {
            x.initial = Some(first.read(&a.value));
        }
    }
}
