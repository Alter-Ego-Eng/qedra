//! Facts that are partly unknown, on every model of the repository: what is
//! decided stays so whatever values replace the unknown ones. The values of
//! small types are all tried, of others those at the ends of their range and
//! around the numbers the rules compare with.

mod common;

use std::collections::BTreeMap;

use common::{Obj, Random, candidates, facts, lineage, models, population, written};
use qed_evaluate::{Options, Program, World};
use qed_model::ir::Model;
use qed_model::library::{Judgement, Outcome};
use serde_json::{Value, json};

fn judged(p: &Program, objects: &[Obj]) -> Option<Vec<Judgement>> {
    let json = facts(objects);
    let world = World::of_facts(p, &json, true).unwrap();
    world
        .misfits()
        .is_empty()
        .then(|| world.judge(Options::default()))
}

/// What could stand for the value `name` of an object.
fn others(
    m: &Model,
    w: &common::Written,
    objects: &[Obj],
    o: &Obj,
    name: &str,
    known: Option<usize>,
) -> Vec<Value> {
    let lines = lineage(m, &o.class);
    let attr = lines.iter().flat_map(|c| &c.attrs).find(|a| a.name == name);
    let (mut one, lower, upper) = match attr {
        Some(a) => (
            candidates(m, a, w, objects),
            a.multiplicity.lower,
            a.multiplicity.upper,
        ),
        None => {
            let ends = m.associations.iter().filter(|a| a.ends.len() == 2);
            let e = ends
                .flat_map(|a| [(&a.ends[0], &a.ends[1]), (&a.ends[1], &a.ends[0])])
                .find(|(far, near)| {
                    far.name == name && lines.iter().any(|c| c.id == near.participant)
                });
            let Some((e, _)) = e else {
                return Vec::new();
            };
            let there = objects
                .iter()
                .filter(|x| lineage(m, &x.class).iter().any(|c| c.id == e.participant))
                .map(|x| json!(x.name))
                .collect();
            (there, e.multiplicity.lower, e.multiplicity.upper)
        }
    };
    if upper == Some(1) {
        if lower == 0 {
            one.push(Value::Null);
        }
        return one;
    }
    // Lists: those known, with up to two more at any place.
    let start: Vec<Value> = match (&o.values[name], known) {
        (Value::Array(l), Some(n)) => l[..n].to_vec(),
        _ => Vec::new(),
    };
    let mut out = vec![start.clone()];
    for x in one.iter().take(5) {
        let mut after = start.clone();
        after.push(x.clone());
        let mut before = start.clone();
        before.insert(0, x.clone());
        out.extend([after, before]);
        for y in one.iter().take(4) {
            let mut two = start.clone();
            two.insert(0, x.clone());
            two.push(y.clone());
            out.push(two);
        }
    }
    let fits = |n: usize| lower <= n as i64 && upper.is_none_or(|u| n as i64 <= u);
    out.into_iter()
        .filter(|l| fits(l.len()))
        .map(Value::Array)
        .collect()
}

/// The most ways to replace the unknown values that are tried.
const TRIES: usize = 60;

#[derive(Default, Debug)]
struct Counts {
    decided: usize,
    undecided: usize,
    /// Undecided, though every value tried gives the same.
    cautious: usize,
    tried: usize,
}

#[test]
fn what_is_decided_stays_so_whatever_the_unknown_values_are() {
    common::deep(compare_all);
}

fn compare_all() {
    let mut counts = Counts::default();
    for (i, (name, model)) in models().into_iter().enumerate() {
        if model.classes.iter().all(|c| c.invariants.is_empty()) && model.preferences.is_empty() {
            continue;
        }
        let program = Program::new(model.clone());
        let w = written(&model);
        for seed in 1..=8 {
            let mut r = Random(seed * 104_729 + i as u64);
            let made = population(&model, &w, 2, &mut r);
            if judged(&program, &made).is_none() {
                continue;
            }
            // One, two or three values are not known.
            let mut partly = made.clone();
            let mut gone: Vec<(usize, String, Vec<Value>)> = Vec::new();
            for _ in 0..1 + r.below(3) {
                let at = r.below(made.len());
                let names: Vec<&String> = made[at].values.keys().collect();
                if names.is_empty() {
                    continue;
                }
                let feature = (*r.one(&names)).clone();
                if gone.iter().any(|(o, f, _)| *o == at && *f == feature) {
                    continue;
                }
                // Of a list, sometimes an item, sometimes that it goes on.
                let known = match &made[at].values[&feature] {
                    Value::Array(l) => Some(r.below(l.len() + 1)),
                    _ => None,
                };
                let all = others(&model, &w, &made, &made[at], &feature, known);
                if all.is_empty() {
                    continue;
                }
                let mut unknown = json!({"unknown": "lost"});
                if let (Some(n), Value::Array(l)) = (known, &made[at].values[&feature]) {
                    unknown["known"] = json!(l[..n]);
                }
                partly[at].values.insert(feature.clone(), unknown);
                gone.push((at, feature, all));
            }
            let Some(said) = judged(&program, &partly) else {
                continue;
            };
            let decided: BTreeMap<(&str, &str), &Judgement> = said
                .iter()
                .map(|j| ((j.object.as_str(), j.element.as_str()), j))
                .collect();
            let mut same: BTreeMap<(String, String), Option<Outcome>> = BTreeMap::new();
            let total: usize = gone.iter().map(|(_, _, a)| a.len()).product();
            for n in 0..total.min(TRIES) {
                // All of them when they are few, else some.
                let mut pick = if total <= TRIES { n } else { r.below(total) };
                let mut full = made.clone();
                for (at, feature, all) in &gone {
                    let v = all[pick % all.len()].clone();
                    full[*at].values.insert(feature.clone(), v);
                    pick /= all.len();
                }
                let Some(all) = judged(&program, &full) else {
                    continue;
                };
                counts.tried += 1;
                for j in all {
                    let before = decided[&(j.object.as_str(), j.element.as_str())];
                    if before.outcome != Outcome::Undecided {
                        assert_eq!(
                            before.outcome,
                            j.outcome,
                            "{name}: {} on {} with {gone:?}\n{}\n{}",
                            j.element,
                            j.object,
                            facts(&partly),
                            facts(&full)
                        );
                    }
                    let key = (j.object, j.element);
                    let first = same.entry(key).or_insert_with(|| Some(j.outcome.clone()));
                    if first.as_ref() != Some(&j.outcome) {
                        *first = None;
                    }
                }
            }
            for j in &said {
                if j.outcome == Outcome::Undecided {
                    counts.undecided += 1;
                    let key = (j.object.clone(), j.element.clone());
                    if let Some(Some(o)) = same.get(&key)
                        && *o != Outcome::Undecided
                    {
                        counts.cautious += 1;
                    }
                } else {
                    counts.decided += 1;
                }
            }
        }
    }
    eprintln!("{counts:?}");
    assert!(
        counts.decided > 3_000 && counts.undecided > 200 && counts.tried > 5_000,
        "{counts:?}"
    );
}
