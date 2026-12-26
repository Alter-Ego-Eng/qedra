//! Back to back with the simulator's evaluator (`qed_sim`), on every class
//! a fixed-size target holds: the same rules, on the objects events reach
//! and on objects made at random.

mod common;

use common::{Random, models};
use qed_cartridge_api::bounded;
use qed_evaluate::{Options, Program, World};
use qed_model::library::Outcome;
use qed_sim::{Limits, Object, Sim, Val, suite};
use serde_json::{Value, json};

const LIMITS: Limits = Limits {
    states: 100,
    tests: 40,
    combinations: 16,
    search: 300,
    walks: 5,
    walk_length: 20,
    seed: 3,
};

#[test]
fn the_simulator_and_the_evaluator_agree() {
    common::deep(compare_all);
}

fn compare_all() {
    let (mut holds, mut fails) = (0, 0);
    for (name, model) in models() {
        let lowered = qed_model::lowering::lower(&model);
        let Ok(classes) = Sim::classes(&lowered) else {
            continue;
        };
        let program = Program::new(model.clone());
        for sim in &classes {
            let class = sim.class();
            if class.class.invariants.is_empty() {
                continue;
            }
            let mut objects = Vec::new();
            for test in suite(sim, LIMITS).tests {
                let (_, mut obj) = sim.init();
                for step in &test {
                    obj = sim.fire(&obj, step).1;
                    objects.push(obj.clone());
                }
            }
            let mut r = Random(11);
            for _ in 0..200 {
                let mut one = |v: &bounded::Value| random(v, &model, &mut r);
                objects.push(Object {
                    state: 0,
                    values: class.values.iter().map(&mut one).collect(),
                });
            }
            let facts: Vec<Value> = objects
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let values: serde_json::Map<String, Value> = class
                        .values
                        .iter()
                        .zip(&o.values)
                        // Lowering adds the counters of timed transitions.
                        .filter(|(v, _)| {
                            let mut all = model.classes.iter().flat_map(|c| &c.attrs);
                            all.any(|a| a.id == v.attr.id)
                        })
                        .map(|(v, x)| (v.attr.name.clone(), written(x, &v.attr.r#type, &model)))
                        .collect();
                    json!({"class": class.class.name, "name": format!("o{i}"),
                           "typed": true, "values": values})
                })
                .collect();
            let world = World::of_facts(&program, &Value::Array(facts).to_string(), true).unwrap();
            assert!(world.misfits().is_empty(), "{name}: {:?}", world.misfits());
            for j in world.judge(Options::default()) {
                let at: usize = j.object[1..].parse().unwrap();
                let rule = class.class.invariants.iter().find(|r| r.id == j.element);
                let Some(rule) = rule else { continue };
                let there = sim.holds_expr(&objects[at], &rule.expr);
                let here = match j.outcome {
                    Outcome::Holds => Some(true),
                    Outcome::Fails => Some(false),
                    _ => None,
                };
                assert_eq!(here, there, "{name}: {} on {:?}", j.element, objects[at]);
                match here {
                    Some(true) => holds += 1,
                    _ => fails += 1,
                }
            }
        }
    }
    eprintln!("{holds} hold, {fails} fail");
    assert!(holds > 1_000 && fails > 100, "{holds} hold, {fails} fail");
}

/// A value within the range of an attribute.
fn random(v: &bounded::Value<'_>, m: &qed_model::ir::Model, r: &mut Random) -> Val {
    use bounded::Kind;
    let mut one = || match &v.kind {
        Kind::BoolKind => Val::Bool(r.below(2) == 0),
        Kind::EnumKind { enumeration } => {
            let e = m.enums.iter().find(|e| &e.id == enumeration);
            Val::Enum(r.below(e.map_or(1, |e| e.literals.len())))
        }
        k => {
            let range = bounded::range(k).unwrap();
            let wide = usize::try_from(range.max - range.min + 1).unwrap_or(1000);
            // Near an end as often as anywhere.
            let step = if r.below(2) == 0 {
                r.below(wide.min(4))
            } else {
                r.below(wide)
            };
            Val::Int(if r.below(2) == 0 {
                range.min + step as i64
            } else {
                range.max - step as i64
            })
        }
    };
    match v.capacity {
        None => one(),
        Some(c) => {
            let n = (c.min(4) + 1) as usize;
            Val::List((0..n - 1).map(|_| one()).collect())
        }
    }
}

fn written(v: &Val, t: &qed_model::ir::TypeRef, m: &qed_model::ir::Model) -> Value {
    match v {
        Val::Int(n) => json!(n),
        Val::Bool(b) => json!(b),
        Val::Enum(i) => {
            let qed_model::ir::TypeRef::EnumTypeRef { target } = t else {
                panic!("an enumeration");
            };
            let e = m.enums.iter().find(|e| &e.id == target).unwrap();
            json!(e.literals[*i].id)
        }
        Val::List(l) => l.iter().map(|x| written(x, t, m)).collect(),
    }
}
