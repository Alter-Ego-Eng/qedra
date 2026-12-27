//! `qed agree DIR --model MODEL`: prove that the generated code in DIR does
//! what the model says (roadmap step 62c): the embedded C, read by CBMC,
//! and the SystemVerilog, read by Yosys, each compared with one meaning of
//! the model by an SMT solver (`qed_sim::agreement`). With both, they agree
//! with each other on every event.

use std::path::Path;

use qed_cartridge_api::bounded;
use qed_cartridge_api::targets;
use qed_model::tuml;
use qed_sim::agreement::{self, Code, Limits, Outcome, Report};
use qed_sim::meaning::Meaning;

use crate::Result;

pub fn run(args: &[&str]) -> Result<()> {
    let mut model_file = None;
    let mut dirs = Vec::new();
    let mut limits = Limits::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--model" => model_file = Some(*it.next().ok_or("--model needs a file")?),
            "--work" => {
                let n = it.next().and_then(|n| n.parse().ok());
                limits.work = n.ok_or("--work needs a number")?;
            }
            "--jobs" => {
                let n = it.next().and_then(|n| n.parse().ok());
                limits.jobs = n.ok_or("--jobs needs a number")?;
            }
            "--keep" => limits.keep = Some(it.next().ok_or("--keep needs a folder")?.into()),
            other if other.starts_with("--") => {
                return Err(format!("qed agree: unexpected argument {other:?}").into());
            }
            dir => dirs.push(dir),
        }
    }
    let model_file = model_file.ok_or("qed agree DIR... --model MODEL")?;
    let text = std::fs::read_to_string(model_file)?;
    let model = tuml::parse(&text).map_err(|e| format!("{model_file}: {e}"))?;
    let model = qed_model::lowering::lower(&model);
    let mut found = Vec::new();
    for dir in &dirs {
        found.extend(codes(
            Path::new(dir),
            &qed_cartridge_api::rust::snake(&model.name),
        ));
    }
    if found.is_empty() {
        return Err("qed agree: no generated C or SystemVerilog there".into());
    }
    let mut failed = false;
    // The meaning itself: its numbers are the model's.
    let procedures = agreement::procedures(&model)?;
    let classes = bounded::classes(&model, targets::c())?;
    for class in classes.iter().filter(|c| c.machine.is_some()) {
        let meaning = Meaning {
            model: &model,
            class,
            procedures: &procedures,
        };
        failed |= !show(&agreement::fits(&meaning, &limits)?);
    }
    for code in &found {
        for r in agreement::agree(&model, code, &limits)? {
            failed |= !show(&r);
        }
    }
    if failed {
        return Err("not proved: the code is not shown to do what the model says".into());
    }
    if found.len() > 1 {
        println!(
            "The C and the SystemVerilog do the same: from the reset, whatever the events, in any number"
        );
    }
    Ok(())
}

/// The generated code a folder holds: itself, or in the folders of its
/// cartridges.
fn codes(dir: &Path, model: &str) -> Vec<Code> {
    let mut out = Vec::new();
    for d in [
        dir.to_path_buf(),
        dir.join("c-embedded"),
        dir.join("verilog"),
    ] {
        if d.join(format!("{model}.c")).is_file() {
            out.push(Code::C(d.clone()));
        }
        if d.join(format!("{model}_pkg.sv")).is_file() {
            out.push(Code::SystemVerilog(d));
        }
    }
    out
}

/// Print what was asked and how it ended; whether all of it is proved.
fn show(r: &Report) -> bool {
    let cost = format!("{} steps of the solver, {:.0} MB", r.work(), r.memory());
    if r.proved() {
        let what: Vec<&str> = r.claims.iter().map(|c| c.what.as_str()).collect();
        match r.target {
            "model" => println!(
                "{}: no calculation of the model leaves 32 bits ({cost})",
                r.class
            ),
            t => println!(
                "{}: the {t} does what the model says, proved: {}; a run through each of the {} transitions ({cost})",
                r.class,
                what.join(", "),
                r.transitions
            ),
        }
        return true;
    }
    println!("{}: {}: NOT proved ({cost})", r.class, r.target);
    for c in &r.claims {
        match &c.outcome {
            Outcome::Proved => {}
            Outcome::Differs(case) => {
                println!("  {}: differs", c.what);
                for line in case.lines() {
                    println!("    {line}");
                }
            }
            Outcome::Unknown(why) => println!("  {}: no answer: {why}", c.what),
        }
    }
    false
}
