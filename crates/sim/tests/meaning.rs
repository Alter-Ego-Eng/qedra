//! The meaning of an event as SMT-LIB (step 62c) and the interpreter of
//! procedures, back to back on every model of the repository a fixed-size
//! target can hold: on objects the derived tests reach, objects near them
//! and objects at the ends of the ranges, with arguments at and around the
//! ends of theirs, the solver finds no other answer and no other object
//! than the interpreter gives. The same for whether the rules hold, and
//! for what each query gives. Both over whole numbers and over 32 bits.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use qed_cartridge_api::bounded::{self, Kind};
use qed_cartridge_api::procedure;
use qed_cartridge_api::targets::{self, Outcome};
use qed_model::ir::Model;
use qed_sim::meaning::{Meaning, Names, Numbers, Object as Unknown, Script};
use qed_sim::{Limits, Object, Sim, Step, Val, neighbours};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const LIMITS: Limits = Limits {
    states: 60,
    tests: 60,
    combinations: 32,
    search: 500,
    walks: 10,
    walk_length: 20,
    seed: 1,
};

/// The most cases of one event, over each kind of number.
const CASES: usize = 150;

fn models() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in ["model/domain", "model/fixtures"] {
        let found = std::fs::read_dir(Path::new(ROOT).join(dir)).unwrap();
        let found = found.map(|e| e.unwrap().path());
        out.extend(found.filter(|p| p.extension().is_some_and(|x| x == "tuml")));
    }
    out.sort();
    out
}

fn has_z3() -> bool {
    let z3 = Command::new("z3").arg("--version").output().is_ok();
    // The checks that rely on this test say that it must not be left out.
    assert!(
        z3 || std::env::var_os("QED_NEED_Z3").is_none(),
        "z3 is not installed"
    );
    if !z3 {
        eprintln!("z3 not found: the meaning is not compared with the interpreter");
    }
    z3
}

/// The solver's answers, one a line.
fn solved(script: &str) -> Vec<String> {
    let mut z3 = Command::new("z3")
        .arg("-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = z3.stdin.take().unwrap();
    let text = script.to_string();
    let writer = std::thread::spawn(move || {
        use std::io::Write as _;
        input.write_all(text.as_bytes()).unwrap();
    });
    let out = z3.wait_with_output().unwrap();
    writer.join().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    out.lines().map(str::to_string).collect()
}

/// The numbers of an object, a list as its count and as many elements as it
/// can hold: past the last, a number no list holds.
fn numbers(sim: &Sim<'_>, obj: &Object) -> Vec<i64> {
    let number = |v: &Val| match v {
        Val::Int(n) => *n,
        Val::Bool(b) => i64::from(*b),
        Val::Enum(i) => *i as i64,
        Val::List(_) => unreachable!("a list of lists"),
    };
    let mut out = vec![obj.state as i64];
    for (v, x) in sim.class().values.iter().zip(&obj.values) {
        match x {
            Val::List(items) => {
                out.push(items.len() as i64);
                let past = std::iter::repeat_n(987_654, v.capacity.unwrap() as usize);
                let held = items.iter().map(number);
                out.extend(held.chain(past).take(v.capacity.unwrap() as usize));
            }
            x => out.push(number(x)),
        }
    }
    out
}

/// Objects the model allows: those the events reach, those near them, and
/// those of the ends of the ranges.
fn objects(sim: &Sim<'_>, model: &Model) -> Vec<Object> {
    let mut out = vec![sim.init().1];
    for test in &qed_sim::suite(sim, LIMITS).tests {
        let mut obj = sim.init().1;
        for step in test {
            obj = sim.fire(&obj, step).1;
            if !out.contains(&obj) {
                out.push(obj.clone());
            }
        }
    }
    out.truncate(80);
    // The ends of the ranges, moved from one attribute to the next.
    let states = sim.class().machine.unwrap().states.len();
    for turn in 0..60usize {
        let one = |k: &Kind, i: usize| match k {
            Kind::IntKind { range: r } => {
                let ends = [
                    r.min,
                    r.max,
                    (r.min + r.max) / 2,
                    r.max - 1,
                    r.min + 1,
                    0,
                    1,
                ];
                let x = ends[(turn / 2 + i * 3) % ends.len()];
                Val::Int(x.clamp(r.min, r.max))
            }
            Kind::BoolKind => Val::Bool((turn + i).is_multiple_of(2)),
            Kind::EnumKind { enumeration } => {
                let e = model.enums.iter().find(|e| e.id == *enumeration).unwrap();
                Val::Enum((turn + i) % e.literals.len())
            }
        };
        let values = sim.class().values.iter().enumerate();
        let values = values.map(|(i, v)| match v.capacity {
            None => one(&v.kind, i),
            Some(n) => {
                let count = (turn + i) % (n as usize + 1);
                Val::List((0..count).map(|k| one(&v.kind, i + k)).collect())
            }
        });
        out.push(Object {
            state: turn % states,
            values: values.collect(),
        });
    }
    out.retain(|o| sim.rules_hold(o));
    out
}

fn equal(names: &[String], values: &[i64], n: Numbers) -> String {
    let pairs = names.iter().zip(values);
    let pairs = pairs.map(|(x, v)| format!("(= {x} {})", n.wide(*v)));
    format!("(and true {})", pairs.collect::<Vec<_>>().join(" "))
}

/// The declarations of the integrator's functions, each made a function
/// that gives one unknown number, which a case then says.
fn with_results(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("(declare-fun ") {
            let (name, rest) = rest.split_once(" (").unwrap();
            let (sorts, result) = rest.rsplit_once(") ").unwrap();
            let result = result.strip_suffix(')').unwrap();
            let many = sorts.matches("BitVec").count() + sorts.matches("Int").count();
            let sort = if sorts.contains("Int") {
                "Int"
            } else {
                "(_ BitVec 64)"
            };
            let given: String = (0..many).map(|i| format!("(p{i} {sort}) ")).collect();
            let _ = writeln!(
                out,
                "(declare-const {name}.gives {result})\n(define-fun {name} ({given}) {result} {name}.gives)"
            );
        } else {
            let _ = writeln!(out, "{line}");
        }
    }
    out
}

/// What the case's calls give, or none when it cannot be said: a function
/// called twice, or one that gives nothing and may not.
fn results(
    m: &Meaning<'_>,
    e: usize,
    fired: Option<&str>,
    step: &Step,
    n: Numbers,
) -> Option<String> {
    let short = |v: i64| match n {
        Numbers::Whole => n.number(v),
        Numbers::Bits => format!("(_ bv{} 32)", (v as i32).cast_unsigned()),
    };
    let mut out = String::from("true");
    let Some(fired) = fired else { return Some(out) };
    let mut given = step.results.iter();
    let mut seen = Vec::new();
    let branch = m
        .procedure(e)?
        .branches
        .iter()
        .find(|b| b.transition == fired)?;
    for c in &branch.calls {
        let op = m.model.operations.iter().find(|o| o.id == c.operation)?;
        if !op.cases.is_empty() {
            continue;
        }
        if seen.contains(&&c.operation) {
            return None;
        }
        seen.push(&c.operation);
        let name = format!(
            "__CPROVER_uninterpreted_{}",
            qed_cartridge_api::rust::snake(&op.name)
        );
        let (value, refuses) = match given.next().copied().flatten() {
            Some(v) => (v, 0),
            None if op.refuses => (0, 1),
            None => return None,
        };
        let _ = write!(
            out,
            " (= {name}.gives {}) (= {name}_refuses.gives {})",
            short(value),
            short(refuses)
        );
    }
    Some(out)
}

fn answer(o: Outcome) -> i64 {
    match o {
        Outcome::Ok => 0,
        Outcome::OutOfRange => 1,
        Outcome::NotAllowed => 2,
        Outcome::Refused => 3,
        Outcome::RuleBroken => 4,
        Outcome::InvalidArgument => 5,
    }
}

/// Ask for every case; how many there were.
fn none_differs(text: &str, cases: &[String], what: &str) -> usize {
    let asked: String = cases
        .iter()
        .map(|c| format!("(push)\n(assert {c})\n(check-sat)\n(pop)\n"))
        .collect();
    let said = solved(&format!("{text}{asked}"));
    assert_eq!(said.len(), cases.len(), "{what}: {:?}", said.first());
    for (s, c) in said.iter().zip(cases) {
        assert_eq!(
            s, "unsat",
            "{what}: the interpreter and the meaning differ: {c}"
        );
    }
    cases.len()
}

fn raw(o: &Unknown) -> Vec<String> {
    o.raw.iter().map(|p| p.term.clone()).collect()
}

fn started(m: &Meaning<'_>, n: Numbers) -> (Script, Unknown) {
    let mut s = Script::new(n);
    let object = m.object(&mut s);
    (s, object)
}

#[test]
fn the_meaning_and_the_interpreter_agree() {
    if !has_z3() {
        return;
    }
    let (mut classes, mut cases) = (0, 0);
    for file in models() {
        let text = std::fs::read_to_string(&file).unwrap();
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        let model = qed_model::lowering::lower(&model);
        let Ok(sims) = Sim::classes(&model) else {
            continue;
        };
        let procedures = procedure::transformed(&model, targets::c()).unwrap();
        let bounded = bounded::classes(&model, targets::c()).unwrap();
        for sim in &sims {
            let class = bounded.iter().find(|c| c.class.id == sim.class().class.id);
            let m = Meaning {
                model: &model,
                class: class.unwrap(),
                procedures: &procedures,
            };
            let what = format!("{} {}", file.display(), sim.name());
            classes += 1;
            let objects = objects(sim, &model);
            assert!(objects.len() > 2, "{what}: {} objects", objects.len());
            for n in [Numbers::Whole, Numbers::Bits] {
                cases += rules(sim, &m, n, &objects, &what);
                for e in 0..m.class.events.len() {
                    cases += events(sim, &m, n, e, &objects, &what);
                }
                cases += queries(sim, &m, n, &objects, &what);
            }
        }
    }
    eprintln!("{classes} classes, {cases} cases");
    assert!(
        classes >= 9 && cases > 5_000,
        "{classes} classes, {cases} cases"
    );
}

fn rules(sim: &Sim<'_>, m: &Meaning<'_>, n: Numbers, objects: &[Object], what: &str) -> usize {
    let (mut s, object) = started(m, n);
    let kept = m.keeps(&mut s, &object.fields).unwrap();
    let mut near = neighbours(sim, LIMITS);
    near.truncate(CASES);
    near.extend(objects.iter().cloned());
    let cases = near.iter().map(|o| {
        let holds = sim.rules_hold(o);
        let given = equal(&raw(&object), &numbers(sim, o), n);
        format!("(and {given} {} (distinct {kept} {holds}))", object.fits)
    });
    none_differs(
        &s.text,
        &cases.collect::<Vec<_>>(),
        &format!("{what}: rules"),
    )
}

fn events(
    sim: &Sim<'_>,
    m: &Meaning<'_>,
    n: Numbers,
    e: usize,
    objects: &[Object],
    what: &str,
) -> usize {
    let (mut s, object) = started(m, n);
    let (names, given, _): (Names, _, _) = m.arguments(&mut s, e);
    m.externals(&mut s);
    let effect = m.event(&mut s, &object.fields, &names, e).unwrap();
    let procedure = m.procedure(e).unwrap();
    let steps: Vec<Step> = sim
        .steps(LIMITS.combinations)
        .into_iter()
        .filter(|x| x.event == e)
        .collect();
    let mut cases = Vec::new();
    // Every object with some steps, every step with some objects.
    let all = objects.len() * steps.len();
    let stride = all.div_ceil(CASES).max(1) | 1;
    for k in (0..all).step_by(stride) {
        let (o, step) = (&objects[k % objects.len()], &steps[k / objects.len()]);
        let (outcome, after, fired) = sim.perform(procedure, o, step);
        let Some(results) = results(m, e, fired.as_deref(), step, n) else {
            continue;
        };
        let after: Vec<String> = numbers(sim, &after).iter().map(|x| n.wide(*x)).collect();
        let same = m.same(n, &effect.after, &after);
        cases.push(format!(
            "(and {} {} {results} (not (and (= {} {}) {same})))",
            equal(&raw(&object), &numbers(sim, o), n),
            equal(&given, &step.args, n),
            effect.answer,
            n.number(answer(outcome))
        ));
    }
    let event = &m.class.events[e].name;
    none_differs(&with_results(&s.text), &cases, &format!("{what}: {event}"))
}

fn queries(sim: &Sim<'_>, m: &Meaning<'_>, n: Numbers, objects: &[Object], what: &str) -> usize {
    let mut done = 0;
    for (nth, (k, q)) in m.queries().into_iter().enumerate() {
        let (mut s, object) = started(m, n);
        let (names, given, _) = m.asked(&mut s, q);
        let gives = m.query(&mut s, &object.fields, &names, k).unwrap();
        let list = &m.procedures.selections[k].list;
        let place = m.class.values.iter().position(|v| v.attr.id == *list);
        let mut cases = Vec::new();
        for o in objects {
            let Val::List(items) = &o.values[place.unwrap()] else {
                panic!("a query of no list");
            };
            for args in &sim.queries()[nth].2 {
                let (outside, found) = match sim.answer(o, nth, args) {
                    Ok(found) => (false, found),
                    Err(_) => (true, Vec::new()),
                };
                // The elements at the positions given are those found, in
                // their order.
                let mut chosen = vec![format!("(= {} {outside})", gives.outside)];
                let mut left = found.iter().peekable();
                for (i, p) in gives.positions.iter().enumerate() {
                    let item = items.get(i);
                    // Equal elements are given together or not at all.
                    let here = item.is_some() && left.peek() == Some(&item.unwrap());
                    if here {
                        left.next();
                    }
                    chosen.push(format!("(= {p} {here})"));
                }
                cases.push(format!(
                    "(and {} {} (not (and {})))",
                    equal(&raw(&object), &numbers(sim, o), n),
                    equal(&given, args, n),
                    chosen.join(" ")
                ));
            }
        }
        cases.truncate(3 * CASES);
        done += none_differs(&s.text, &cases, &format!("{what}: {}", q.name));
    }
    done
}
