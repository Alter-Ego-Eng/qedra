//! OMG's test suite of the precise semantics of UML state machines (PSSM),
//! as far as qed can write it (roadmap steps 42a and 42k).
//!
//! `model/pssm/suite.tuml` lists every case under its published name, with
//! the constructs qed has not, or the model written for it, the events to
//! send and what must run, in order. Each action of a model notes when it
//! ran; the simulator, the generated C and the generated `no_std` Rust are
//! sent the events, and must run the same actions in the same order, but in
//! the cases that say why qed differs. The score is kept in
//! `docs/benchmarks/results/pssm.md` (`QED_BLESS=1` writes it).
//!
//! The C needs gcc and the Rust rustc: without gcc the C is skipped.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_model::instances::Datum;
use qed_model::ir::StateMachine;
use qed_model::tuml::{self, names};
use qed_sim::c::Difference;
use qed_sim::{Object, Sim, Step, Val, script};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Default)]
struct Case {
    name: String,
    model: Option<String>,
    events: Vec<String>,
    trace: Vec<String>,
    differs: Option<String>,
    missing: Vec<String>,
}

fn cases() -> Vec<Case> {
    let text = std::fs::read_to_string(format!("{ROOT}/model/pssm/suite.tuml")).unwrap();
    let suite = tuml::parse(&text).unwrap();
    let texts = |d: &Datum| -> Vec<String> {
        let one = |d: &Datum| match d {
            Datum::TextDatum { value } => value.clone(),
            other => panic!("a text is expected, not {other:?}"),
        };
        match d {
            Datum::ListDatum { items } => items.iter().map(one).collect(),
            d => vec![one(d)],
        }
    };
    suite
        .instances
        .iter()
        .map(|i| {
            let mut c = Case::default();
            for s in &i.slots {
                let all = texts(&s.value);
                let first = all.first().cloned();
                match names::last_segment(&s.feature) {
                    "name" => c.name = first.unwrap(),
                    "model" => c.model = first,
                    "events" => c.events = all,
                    "trace" => c.trace = all,
                    "differs" => c.differs = first,
                    "missing" => c.missing = all,
                    other => panic!("{other}"),
                }
            }
            c
        })
        .collect()
}

/// The events of a case as the steps of a test. An event that no state
/// takes, since what it leaves is finished and left at once, is none of the
/// flat machine: it changes nothing, and is not sent.
fn steps(sim: &Sim<'_>, written: &StateMachine, events: &[String]) -> Vec<Step> {
    let events = events.iter().filter_map(|e| {
        let known = |n: &str| names::words(n) == *e;
        assert!(
            written.transitions.iter().any(|t| known(&t.event.name)),
            "no event {e}"
        );
        sim.events().iter().position(|(n, _)| known(n))
    });
    events
        .map(|event| Step {
            event,
            args: Vec::new(),
            results: Vec::new(),
        })
        .collect()
}

/// What ran from one object to the next: the attributes set since, in the
/// order of the steps they note.
fn ran(names: &[String], before: Option<&Object>, after: &Object) -> Vec<String> {
    let at = |o: &Object, k: usize| match o.values[k] {
        Val::Int(n) => n,
        _ => panic!("{} is a number", names[k]),
    };
    let since = before.map_or(0, |o| at(o, 0));
    let mut out: BTreeMap<i64, String> = BTreeMap::new();
    for (k, n) in names.iter().enumerate().skip(1) {
        if at(after, k) > since {
            out.insert(at(after, k), names::words(n));
        }
    }
    assert_eq!(
        out.len() as i64,
        at(after, 0) - since,
        "an action runs once in each event"
    );
    out.into_values().collect()
}

fn work(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-pssm-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn generate(cartridge: &dyn Cartridge, id: &str, model: &qed_model::ir::Model, dir: &Path) {
    let mut out = Emitter::default();
    cartridge
        .generate(
            &Input {
                used: &[],
                model,
                profile: "embedded",
                platform: None,
                cartridges: &[id.to_string()],
                settings: None,
            },
            &mut out,
        )
        .unwrap();
    for (p, t) in out.files() {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
}

type Test = (String, Vec<String>);

fn on_c(sim: &Sim<'_>, model: &qed_model::ir::Model, test: &Test) -> Option<Difference> {
    let prefix = qed_cartridge_api::rust::snake(&model.name);
    let dir = work(&format!("{prefix}-c"));
    generate(
        &qed_cartridge_c_embedded::CEmbedded,
        "c-embedded",
        model,
        &dir,
    );
    let read = |f: String| std::fs::read_to_string(dir.join(f)).unwrap();
    let (c, header) = (read(format!("{prefix}.c")), read(format!("{prefix}.h")));
    let driver = qed_sim::c::driver(sim, &prefix, &header).unwrap();
    let exe = qed_sim::c::compile(&dir, &dir, &prefix, &c, &driver).unwrap();
    let d = qed_sim::c::first_difference(&exe, std::slice::from_ref(test)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    d
}

fn on_rust(sim: &Sim<'_>, model: &qed_model::ir::Model, test: &Test) -> Option<Difference> {
    let dir = work(&format!("{}-rust", model.name));
    generate(
        &qed_cartridge_rust_no_std::RustNoStd,
        "rust-no-std",
        model,
        &dir,
    );
    let d = qed_sim::rust::run(sim, &dir, std::slice::from_ref(test)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    d
}

#[test]
fn the_cases_qed_can_write_run_as_published() {
    let gcc = Command::new("gcc").arg("--version").output().is_ok();
    if !gcc {
        eprintln!("gcc not found: the cases are not run on the generated C");
    }
    let cases = cases();
    let mut names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), cases.len(), "each case is listed once");
    let (mut agree, mut differ) = (Vec::new(), Vec::new());
    for case in &cases {
        let Some(file) = &case.model else {
            assert!(
                !case.missing.is_empty(),
                "{}: neither written nor said why not",
                case.name
            );
            continue;
        };
        assert!(case.missing.is_empty(), "{}", case.name);
        let path = format!("{ROOT}/model/pssm/{file}.tuml");
        let text = std::fs::read_to_string(&path).unwrap();
        let written = tuml::parse(&text).unwrap();
        let model = qed_model::lowering::lower(&written);
        let sims = Sim::classes(&model).unwrap();
        let sim = &sims[0];
        let values: Vec<String> = sim.values().into_iter().map(|v| v.0).collect();
        // The simulator.
        let (_, mut object) = sim.init();
        let mut trace = ran(&values, None, &object);
        let machine = written.classes[0].statemachine.as_ref().unwrap();
        let steps = steps(sim, machine, &case.events);
        for step in &steps {
            let (_, after, _) = sim.fire(&object, step);
            trace.extend(ran(&values, Some(&object), &after));
            object = after;
        }
        if case.differs.is_none() {
            assert_eq!(trace, case.trace, "{}", case.name);
            agree.push(case);
        } else {
            assert_ne!(trace, case.trace, "{}: it agrees now", case.name);
            differ.push(case);
        }
        // The generated code, after each event: outcome, state and values.
        let events: Vec<String> = sim
            .events()
            .into_iter()
            .map(|(n, _)| qed_cartridge_api::rust::snake(&n))
            .collect();
        let test = script(sim, &events, &steps);
        if gcc {
            assert_eq!(on_c(sim, &model, &test), None, "{}: the C", case.name);
        }
        assert_eq!(on_rust(sim, &model, &test), None, "{}: the Rust", case.name);
    }
    let page = page(&cases, &agree, &differ);
    let path = format!("{ROOT}/docs/benchmarks/results/pssm.md");
    if std::env::var_os("QED_BLESS").is_some() {
        std::fs::write(&path, page).unwrap();
    } else {
        let kept = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(kept, page, "QED_BLESS=1 writes the score");
    }
}

fn page(cases: &[Case], agree: &[&Case], differ: &[&Case]) -> String {
    let mut s = String::from(
        "# OMG's state machine tests\n\n\
         The test suite of OMG's [Precise Semantics of UML State Machines](https://www.omg.org/spec/PSSM/)\n\
         (PSSM), case by case, under the published names. A case counts as written when each UML\n\
         construct it uses has one in qed; the models are our own (`model/pssm/`), and none of OMG's\n\
         files is copied. Each written case is sent the events of the suite, and what runs, in\n\
         order, is compared with the trace the suite expects: on the simulator, on the generated\n\
         C and on the generated `no_std` Rust. An event that no transition names is not sent.\n\
         The cases and their traces were read in the copy of the suite that\n\
         [Eclipse Papyrus Moka](https://eclipse.googlesource.com/papyrus/org.eclipse.papyrus-moka/)\n\
         publishes with its sources, as omg.org refuses automated downloads: OMG's last revision\n\
         may count otherwise. Written by `crates/sim/tests/pssm.rs`.\n\n",
    );
    let written = agree.len() + differ.len();
    let _ = writeln!(
        s,
        "| Cases | Written in qed | Run as published | Run otherwise | Not written |"
    );
    let _ = writeln!(s, "| ---: | ---: | ---: | ---: | ---: |");
    let _ = writeln!(
        s,
        "| {} | {written} | {} | {} | {} |\n",
        cases.len(),
        agree.len(),
        differ.len(),
        cases.len() - written
    );
    s.push_str(
        "Read as: qed says little of the suite yet, and means the same where it does, but for one\n\
         case. In every case the suite's machine ends by sending a signal to its tester, which qed\n\
         has not either; the traces do not show it.\n\n## Written\n\n| Case | Model | |\n| --- | --- | --- |\n",
    );
    for c in cases.iter().filter(|c| c.model.is_some()) {
        let file = c.model.as_deref().unwrap_or("");
        let said = c.differs.as_ref().map_or("as published".to_string(), |d| {
            format!("**otherwise**: {d}")
        });
        let _ = writeln!(
            s,
            "| {} | [`{file}.tuml`](../../../model/pssm/{file}.tuml) | {said} |",
            c.name
        );
    }
    s.push_str("\n## Not written, by what is missing\n\n| Missing in qed | Cases that need it | of which need nothing else |\n| --- | ---: | ---: |\n");
    let mut by: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for c in cases {
        for m in &c.missing {
            let e = by.entry(m).or_default();
            e.0 += 1;
            e.1 += usize::from(c.missing.len() == 1);
        }
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|(m, (n, _))| (std::cmp::Reverse(*n), *m));
    for (m, (n, alone)) in by {
        let _ = writeln!(s, "| {m} | {n} | {alone} |");
    }
    s.push_str("\n| Case | Missing |\n| --- | --- |\n");
    for c in cases.iter().filter(|c| c.model.is_none()) {
        let _ = writeln!(s, "| {} | {} |", c.name, c.missing.join(", "));
    }
    s
}
