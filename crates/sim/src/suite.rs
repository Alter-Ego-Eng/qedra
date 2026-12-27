//! Tests derived from the model (step 18d): a breadth-first search over
//! the reachable objects with boundary values of every parameter, then
//! seeded random walks. Not part of the interpreter's port: it chooses
//! what the interpreter is run on.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

use super::*;

/// Limits of the test derivation.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Objects explored by the breadth-first search.
    pub states: usize,
    /// Sequences kept from the search.
    pub tests: usize,
    /// Argument combinations tried per event.
    pub combinations: usize,
    /// Objects expanded by the search for each transition not yet fired.
    pub search: usize,
    pub walks: usize,
    pub walk_length: usize,
    pub seed: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            states: 2000,
            tests: 4000,
            combinations: 64,
            search: 20_000,
            walks: 300,
            walk_length: 120,
            seed: 1,
        }
    }
}

/// The derived tests, and the transitions they fire.
pub struct Suite {
    pub tests: Vec<Vec<Step>>,
    pub fired: BTreeSet<String>,
}

/// Argument combinations of an event: every combination when there are
/// few, else each parameter's candidates with the others in the middle.
pub(crate) fn combinations(params: &[Vec<i64>], cap: usize) -> Vec<Vec<i64>> {
    let total: usize = params.iter().map(Vec::len).product();
    if total <= cap {
        let mut out = vec![Vec::new()];
        for p in params {
            out = out
                .into_iter()
                .flat_map(|prefix| {
                    p.iter().map(move |v| {
                        let mut x = prefix.clone();
                        x.push(*v);
                        x
                    })
                })
                .collect();
        }
        return out;
    }
    let mid: Vec<i64> = params.iter().map(|p| p[p.len() / 2]).collect();
    let mut out = Vec::new();
    for (i, p) in params.iter().enumerate() {
        for v in p {
            let mut x = mid.clone();
            x[i] = *v;
            if !out.contains(&x) {
                out.push(x);
            }
        }
    }
    out
}

/// An object ranked by how far it is from firing a transition: the
/// condition's distance, whether the state differs, the test's length.
type Ranked = ((i64, bool, usize), Object);

impl Sim<'_> {
    /// Every event with boundary values of its arguments and of the results
    /// of the integrator's functions it calls, at most `most` of each event
    /// where there are more.
    pub fn steps(&self, most: usize) -> Vec<Step> {
        let events = self.events();
        events
            .iter()
            .enumerate()
            .flat_map(|(i, (_, params))| {
                let slots = self.result_slots(i);
                let n = params.len();
                let all: Vec<Vec<i64>> = params
                    .iter()
                    .cloned()
                    .chain(slots.iter().map(|s| (0..s.len() as i64).collect()))
                    .collect();
                combinations(&all, most)
                    .into_iter()
                    .map(move |x| Step {
                        event: i,
                        args: x[..n].to_vec(),
                        results: x[n..]
                            .iter()
                            .zip(&slots)
                            .map(|(k, s)| s[*k as usize])
                            .collect(),
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

/// Derive tests from the model: a breadth-first search, then random walks.
pub fn suite(sim: &Sim<'_>, limits: Limits) -> Suite {
    let steps = sim.steps(limits.combinations);
    let (_, start) = sim.init();
    let mut tests = Vec::new();
    let mut fired = BTreeSet::new();
    let mut seen_keys = BTreeSet::new();
    let mut visited: BTreeMap<Object, Vec<Step>> = BTreeMap::from([(start.clone(), Vec::new())]);
    let mut queue = VecDeque::from([(start, Vec::<Step>::new())]);
    while let Some((obj, path)) = queue.pop_front() {
        for (k, step) in steps.iter().enumerate() {
            let (outcome, next, t) = sim.fire(&obj, step);
            if let Some(t) = &t
                && outcome == Outcome::Ok
            {
                fired.insert(t.clone());
            }
            let key = (obj.state, k, outcome_word(outcome), t);
            let mut seq = path.clone();
            seq.push(step.clone());
            if tests.len() < limits.tests && seen_keys.insert(key) {
                tests.push(seq.clone());
            }
            if visited.len() < limits.states && !visited.contains_key(&next) {
                visited.insert(next.clone(), seq.clone());
                queue.push_back((next, seq));
            }
        }
    }
    // A transition the search did not fire: a best-first search from every
    // object found so far, on how far each is from firing it (the branch
    // distance of its condition, then its source state), e.g. the
    // tenth alarm, many events deep.
    for t in &sim.machine().transitions {
        if fired.contains(&t.id) {
            continue;
        }
        let mut frontier: BinaryHeap<Reverse<Ranked>> = visited
            .iter()
            .map(|(o, p)| {
                let (d, s) = sim.reach(o, t, &steps);
                Reverse(((d, s, p.len()), o.clone()))
            })
            .collect();
        let mut seen: BTreeMap<Object, Vec<Step>> = visited.clone();
        let mut budget = limits.search;
        'search: while let Some(Reverse((_, obj))) = frontier.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let path = seen[&obj].clone();
            for step in &steps {
                let (outcome, next, id) = sim.fire(&obj, step);
                let mut seq = path.clone();
                seq.push(step.clone());
                if outcome == Outcome::Ok && id.as_deref() == Some(t.id.as_str()) {
                    fired.insert(t.id.clone());
                    tests.push(seq);
                    break 'search;
                }
                if let std::collections::btree_map::Entry::Vacant(v) = seen.entry(next.clone()) {
                    let (d, s) = sim.reach(&next, t, &steps);
                    frontier.push(Reverse(((d, s, seq.len()), next)));
                    v.insert(seq);
                }
            }
        }
    }
    // Random walks (xorshift, from the seed): long sequences the search
    // does not reach within its limits.
    let mut x = limits.seed.max(1);
    let mut next_random = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    let mut by_event: Vec<(usize, usize)> = Vec::new();
    for (k, s) in steps.iter().enumerate() {
        match by_event.last_mut() {
            Some((start, n)) if steps[*start].event == s.event => *n += 1,
            _ => by_event.push((k, 1)),
        }
    }
    if !steps.is_empty() {
        for _ in 0..limits.walks {
            let (_, mut obj) = sim.init();
            let mut seq = Vec::new();
            for _ in 0..limits.walk_length {
                // The event first, then its arguments: events with many
                // argument combinations do not crowd out the others.
                let event = by_event[next_random(by_event.len())];
                let step = steps[event.0 + next_random(event.1)].clone();
                let (outcome, after, t) = sim.fire(&obj, &step);
                if let Some(t) = t
                    && outcome == Outcome::Ok
                {
                    fired.insert(t);
                }
                obj = after;
                seq.push(step);
            }
            tests.push(seq);
        }
    }
    Suite { tests, fired }
}

/// Objects one value away from some the events reach, each once: a number
/// one more or less, the other truth value, the next value of an
/// enumeration, a list without its last value or with another last. All
/// within the ranges, so that only a rule can tell them apart.
pub fn neighbours(sim: &Sim<'_>, limits: Limits) -> Vec<Object> {
    let mut reached = BTreeSet::new();
    let (_, start) = sim.init();
    reached.insert(start.clone());
    'tests: for test in &suite(sim, limits).tests {
        let mut obj = start.clone();
        for step in test {
            obj = sim.fire(&obj, step).1;
            reached.insert(obj.clone());
            if reached.len() >= 200 {
                break 'tests;
            }
        }
    }
    let mut out = BTreeSet::new();
    for obj in &reached {
        for (i, v) in sim.class().values.iter().enumerate() {
            let near = |x: &Val| -> Vec<Val> {
                match (x, &v.kind) {
                    (Val::Int(n), k) => {
                        let fits =
                            |x: &i64| bounded::range(k).is_none_or(|r| r.min <= *x && *x <= r.max);
                        let near = [n - 1, n + 1].into_iter().filter(fits);
                        near.map(Val::Int).collect()
                    }
                    (Val::Bool(b), _) => vec![Val::Bool(!b)],
                    (Val::Enum(e), Kind::EnumKind { enumeration }) => {
                        let n = sim.enumeration(enumeration).map_or(1, |e| e.literals.len());
                        vec![Val::Enum((e + 1) % n)]
                    }
                    _ => Vec::new(),
                }
            };
            let others: Vec<Val> = match &obj.values[i] {
                Val::List(items) => match items.split_last() {
                    None => Vec::new(),
                    Some((last, rest)) => {
                        let with =
                            |x: Option<Val>| Val::List(rest.iter().cloned().chain(x).collect());
                        let near = near(last).into_iter().map(Some);
                        near.chain([None]).map(with).collect()
                    }
                },
                x => near(x),
            };
            for x in others {
                let mut o = obj.clone();
                o.values[i] = x;
                out.insert(o);
            }
        }
    }
    out.into_iter().collect()
}

/// The driver's line of one step: the event, named as in `names`, its
/// arguments, then what the integrator's functions return.
pub(crate) fn line(names: &[String], step: &Step) -> String {
    let mut input = names[step.event].clone();
    for a in &step.args {
        input.push_str(&format!(" {a}"));
    }
    if !step.results.is_empty() {
        input.push_str(" |");
        for r in &step.results {
            match r {
                Some(v) => input.push_str(&format!(" {v}")),
                None => input.push_str(" refuse"),
            }
        }
    }
    input.push('\n');
    input
}

/// The driver input of a test (`init`, then one line per event, named as
/// in `names`) and the lines the model expects.
pub fn script(sim: &Sim<'_>, names: &[String], test: &[Step]) -> (String, Vec<String>) {
    let (o, mut obj) = sim.init();
    let mut input = String::from("init\n");
    let mut expected = vec![sim.show(o, &obj)];
    for step in test {
        input.push_str(&line(names, step));
        let (o, after, _) = sim.fire(&obj, step);
        expected.push(sim.show(o, &after));
        obj = after;
    }
    (input, expected)
}
