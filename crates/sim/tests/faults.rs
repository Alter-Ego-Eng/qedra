//! The deliberate faults (step 62b): the list is made of every kind, in a
//! fixed order, and the solver tells a fault that changes something from one
//! that does not, as the interpreter of procedures shows on the derived
//! tests.

use qed_cartridge_api::procedure::transformed;
use qed_cartridge_api::targets;
use qed_model::ir::Model;
use qed_sim::equivalence::{Verdict, compare};
use qed_sim::faults::{Kind, faults};
use qed_sim::{Limits, Sim, suite};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn model(file: &str) -> Model {
    let text = std::fs::read_to_string(format!("{ROOT}/model/{file}.tuml")).unwrap();
    qed_model::tuml::parse(&text).unwrap()
}

#[test]
fn the_same_list_for_every_target() {
    for file in ["domain/pump", "domain/sampler"] {
        let m = model(file);
        let list = |t| -> Vec<(String, Kind, String, String)> {
            faults(&m, &transformed(&m, t).unwrap())
                .into_iter()
                .map(|f| (f.id, f.kind, f.element, f.what))
                .collect()
        };
        let c = list(targets::c());
        assert_eq!(c, list(targets::systemverilog()), "{file}");
        for kind in Kind::ALL {
            // The pump has no list, the sampler nothing refused everywhere.
            let some = c.iter().any(|f| f.1 == kind);
            assert!(some, "{file}: no fault of the kind `{}`", kind.name());
        }
    }
}

/// The three faults that Frama-C proved before step 62a are in the list.
#[test]
fn the_faults_that_were_proved() {
    let m = model("domain/pump");
    let list = faults(&m, &transformed(&m, targets::c()).unwrap());
    let start = "Pump.Therapy[Programmed->Running on start]";
    for what in ["rate set too", "the state after is Done"] {
        let found = list.iter().any(|f| f.element == start && f.what == what);
        assert!(found, "{what}");
    }
}

/// The interpreter and the solver agree: a fault the derived tests show on
/// the interpreter is one the solver finds, and one the solver proves to
/// change nothing passes every test.
#[test]
fn the_solver_and_the_interpreter_agree() {
    if std::process::Command::new("z3")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("z3 not found: the solver is not compared with the interpreter");
        return;
    }
    let m = model("domain/pump");
    let original = transformed(&m, targets::c()).unwrap();
    let sims = Sim::classes(&m).unwrap();
    let sim = &sims[0];
    let tests = suite(sim, Limits::default()).tests;
    let mut same = 0;
    for f in faults(&m, &original).iter().step_by(5) {
        // The interpreter checks the model's rules, not the procedures'.
        if f.kind == Kind::RuleDropped {
            continue;
        }
        let machine = &f.procedures.machines[0];
        let clean = &original.machines[0];
        let shown = tests.iter().take(400).any(|t| {
            let (_, mut obj) = sim.init();
            t.iter().any(|step| {
                let (a, next, _) = sim.perform(&clean.procedures[step.event], &obj, step);
                let mut wrong = machine.procedures[step.event].clone();
                // The postcondition is the contract's, not the code's.
                wrong.branches.iter_mut().for_each(|b| b.afterwards = None);
                let (b, other, _) = sim.perform_faulty(&wrong, &obj, step);
                let differs = a != b || next != other;
                obj = next;
                differs
            })
        });
        let c = compare(&m, &original, &f.procedures).unwrap();
        match &c.events {
            Verdict::Same => {
                same += 1;
                assert!(
                    !shown,
                    "{}: {}: proved to change nothing",
                    f.element, f.what
                );
            }
            Verdict::Differs => {}
            Verdict::Unknown(w) => panic!("{}: {}: {w}", f.element, f.what),
        }
        assert!(
            shown || c.events == Verdict::Same || f.kind != Kind::NextState,
            "{}: {}: no test shows it",
            f.element,
            f.what
        );
    }
    eprintln!("{same} faults change nothing");
}
