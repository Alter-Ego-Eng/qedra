//! `qed conform DIR --model MODEL`: does the embedded C in DIR (as
//! generated, or edited) behave as the model? Tests derived from the model
//! (`qed-sim`: boundary values, a search over reachable objects, a search
//! toward every transition, random walks) run on the model's interpreter
//! and on the C, compiled with a driver; every step must agree: outcome,
//! state and every value (roadmap step 18d, back-to-back testing).
//! `--binding FILE`: hand-written C or Python, through the binding
//! `qed translate` wrote (steps 20a, 20d): its own functions, fields and
//! constants. DIR holding a `Cargo.toml`: the generated `no_std` Rust.
//! `--learn` (hand-written code): also learn what the code does, by active
//! automata learning with the model as mapper and equivalence oracle
//! (`qed_sim::learn`); `--extra K` makes the final suite complete for K
//! more states; `--machine FILE` writes the learned machine as a diagram.
//! `--library FILE.c`: also run the examples of the operations that file
//! provides to the generated C (step 65k).

use std::path::Path;

use std::collections::BTreeSet;

use qed_model::ir::Model;
use qed_model::tuml;
use qed_sim::scenarios::{Ran, Verdict};
use qed_sim::{Limits, Sim};

use crate::Result;

pub fn run(dir: &str, args: &[&str]) -> Result<()> {
    let mut model_file = None;
    let mut binding_file = None;
    let mut learn = false;
    let mut extra = 0;
    let mut machine_file = None;
    let mut library = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--model" => model_file = Some(*it.next().ok_or("--model needs a file")?),
            "--binding" => binding_file = Some(*it.next().ok_or("--binding needs a file")?),
            "--learn" => learn = true,
            "--extra" => {
                extra = it
                    .next()
                    .and_then(|k| k.parse().ok())
                    .ok_or("--extra needs a number")?;
            }
            "--machine" => machine_file = Some(*it.next().ok_or("--machine needs a file")?),
            "--library" => library = Some(*it.next().ok_or("--library needs a file")?),
            other => return Err(format!("qed conform: unexpected argument {other:?}").into()),
        }
    }
    let model_file = model_file.ok_or("qed conform DIR --model MODEL")?;
    let text = std::fs::read_to_string(model_file)?;
    let model = tuml::parse(&text).map_err(|e| format!("{model_file}: {e}"))?;
    let model = qed_model::lowering::lower(&model);
    let sims = Sim::classes(&model)?;
    if sims.is_empty() {
        return Err(format!("{model_file}: no class has a state machine").into());
    }
    // The C of the c-embedded cartridge: DIR itself, or DIR/c-embedded.
    // Hand-written C, through the binding `qed translate` wrote.
    let binding: Option<qed_model::binding::Binding> = match binding_file {
        Some(f) => Some(qed_model::canonical::from_str(&std::fs::read_to_string(
            f,
        )?)?),
        None => None,
    };
    let base = Path::new(dir);
    let dir = if base.join("c-embedded").is_dir() {
        base.join("c-embedded")
    } else {
        base.to_path_buf()
    };
    let prefix = qed_cartridge_api::rust::snake(&model.name);
    let mut differ = false;
    let mut fired: BTreeSet<String> = BTreeSet::new();
    let mut ran: Vec<Ran> = Vec::new();
    // What runs: the source through its binding, the generated `no_std`
    // Rust (DIR holds its Cargo.toml), or the generated C.
    let lang = match &binding {
        Some(b) if b.source.ends_with(".py") => "Python",
        Some(b) if b.source.ends_with(".rs") => "Rust",
        Some(_) => "C",
        None if base.join("Cargo.toml").is_file() => "Rust",
        None => "C",
    };
    for sim in &sims {
        let r = match &binding {
            Some(b) if lang == "Python" => {
                qed_sim::python::conform(sim, base, b, Limits::default())?
            }
            Some(b) if lang == "Rust" => {
                qed_sim::rust_source::conform(sim, base, b, Limits::default())?
            }
            Some(b) => qed_sim::c::conform_foreign(sim, base, b, Limits::default())?,
            None if lang == "Rust" => qed_sim::rust::conform(sim, base, Limits::default())?,
            None => qed_sim::c::conform(sim, &dir, &prefix, Limits::default())?,
        };
        fired.extend(r.fired_ids.iter().cloned());
        println!(
            "{}: {} tests, {} steps, {}/{} transitions fired",
            sim.name(),
            r.tests,
            r.steps,
            r.fired,
            r.transitions
        );
        match r.difference {
            None => println!(
                "{}: the {lang} behaves as the model on every step",
                sim.name()
            ),
            Some(d) => {
                differ = true;
                println!("{}: the {lang} differs from the model after:", sim.name());
                print!("{}", told(&d, lang));
            }
        }
        for s in &r.scenarios {
            differ |= matches!(s.verdict, Verdict::Differs(_));
            print!("{}", scenario(sim.name(), s, lang));
        }
        ran.extend(r.scenarios);
    }
    if library.is_some() && (binding.is_some() || lang != "C") {
        return Err("--library goes with the generated C".into());
    }
    let examples = match (&binding, lang) {
        (None, "C") => {
            qed_sim::examples::on_c(&model, &sims, &dir, &prefix, library.map(Path::new))?
        }
        (None, _) => {
            qed_sim::examples::not_run(&model, "the operations of the generated Rust are private")
        }
        (Some(_), _) => {
            qed_sim::examples::not_run(&model, "operations of hand-written code are not bound yet")
        }
    };
    for x in &examples {
        differ |= matches!(x.verdict, Verdict::Differs(_));
        print!("{}", example(x, lang));
    }
    if learn {
        let b = binding
            .as_ref()
            .ok_or("--learn needs --binding: it learns hand-written code")?;
        let mut machines = String::new();
        for sim in &sims {
            differ |= learn_class(sim, base, b, lang, extra, &mut machines)?;
        }
        if let Some(f) = machine_file {
            std::fs::write(f, machines)?;
            println!("learned machines: {f}");
        }
    }
    for line in coverage(&model, &fired, &ran, &examples) {
        println!("{line}");
    }
    if differ {
        return Err(format!("the {lang} does not conform to the model").into());
    }
    Ok(())
}

/// Where the code and the model differ: the events, and the two lines.
fn told(d: &qed_sim::c::Difference, lang: &str) -> String {
    let events: String = d.events.iter().map(|e| format!("  {e}\n")).collect();
    // The labels line up: `model: `, `C:     `, `Python:`.
    let code = if lang == "Python" {
        format!(" {}", d.code)
    } else {
        d.code.clone()
    };
    format!(
        "{events}  model: {}\n  {:<7}{code}\n  (each line: outcome, state index, then every value in the order of the class)\n",
        d.model,
        format!("{lang}:"),
    )
}

/// `, checking "R-1" and "R-2"`, or nothing.
fn checking(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|r| format!("\"{r}\"")).collect();
    if quoted.is_empty() {
        String::new()
    } else {
        format!(", checking {}", quoted.join(" and "))
    }
}

/// What came of the examples of an operation or a kind of text.
fn example(x: &qed_sim::examples::Ran, lang: &str) -> String {
    let head = format!("examples of {}{}", x.of, checking(&x.checking));
    match &x.verdict {
        Verdict::Holds => format!(
            "{head}: come true on the {lang} ({} examples)\n",
            x.examples
        ),
        Verdict::Differs(d) => format!(
            "{head}: do not come true on the {lang}:\n  {}\n  model: {}\n  {:<7}{}\n",
            d.events.join("\n  "),
            d.model,
            format!("{lang}:"),
            d.code
        ),
        Verdict::NotRun(why) => format!("{head}: not run: {why}\n"),
    }
}

/// What came of a scenario, by its name and the requirements it checks.
fn scenario(class: &str, s: &Ran, lang: &str) -> String {
    let checking = checking(&s.checking);
    let head = format!("{class}: scenario \"{}\"{checking}", s.name);
    match &s.verdict {
        Verdict::Holds => format!("{head}: comes true on the {lang} ({} steps)\n", s.steps),
        Verdict::Differs(d) => {
            format!(
                "{head}: does not come true on the {lang}, which differs after:\n{}",
                told(d, lang)
            )
        }
        Verdict::NotRun(why) => format!("{head}: not run: {why}\n"),
    }
}

/// Learn what the hand-written code of one class does, and compare it with
/// the model; whether it differs. The learned machine, as Markdown with a
/// diagram, goes to `machines`.
fn learn_class(
    sim: &Sim<'_>,
    base: &Path,
    b: &qed_model::binding::Binding,
    lang: &str,
    extra: usize,
    machines: &mut String,
) -> Result<bool> {
    use qed_sim::learn::{LearnLimits, Program, Verdict, learn};
    let built = match lang {
        "Python" => qed_sim::python::build(sim, base, b)?,
        "Rust" => qed_sim::rust_source::build(sim, base, b)?,
        _ => qed_sim::c::build_foreign(sim, base, b)?,
    };
    let names = sim
        .events()
        .into_iter()
        .map(|(n, _)| qed_cartridge_api::rust::snake(&n))
        .collect();
    let mut program = Program {
        command: Box::new(|| built.command()),
        names,
        runs: 0,
    };
    let coarse = |l: &str| qed_sim::c::coarse(l, &b.results);
    let limits = LearnLimits {
        extra,
        ..LearnLimits::default()
    };
    let r = learn(sim, &mut program, &coarse, limits)?;
    let runs = program.runs;
    println!(
        "{}: learned {} states over {} inputs from the {lang} ({} queries, {} steps, {runs} runs)",
        sim.name(),
        r.states.len(),
        r.inputs.len(),
        r.queries,
        r.steps
    );
    let _ = std::fmt::Write::write_fmt(
        machines,
        format_args!(
            "# {} as learned from the {lang}\n\nInputs: {}.\n\n",
            sim.name(),
            r.inputs.join(", ")
        ),
    );
    if r.states.len() <= 60 {
        machines.push_str("```mermaid\n");
        machines.push_str(&r.mermaid());
        machines.push_str("```\n\n");
    } else {
        let _ = std::fmt::Write::write_fmt(
            machines,
            format_args!("{} states: too many to draw.\n\n", r.states.len()),
        );
    }
    Ok(match r.verdict {
        Verdict::Equivalent { complete_up_to } => {
            println!(
                "{}: the learned machine is the model's: the {lang} answers every sequence of these inputs as the model does, if it has at most {complete_up_to} states (the queries are a complete test suite for that many)",
                sim.name()
            );
            false
        }
        Verdict::Differs {
            events,
            model,
            code,
        } => {
            println!(
                "{}: the {lang} answers differently from the model after:",
                sim.name()
            );
            for e in &events {
                println!("  {e}");
            }
            println!("  model: {model}\n  {:<7}{code}", format!("{lang}:"));
            println!("  (each answer: outcome, then state index)");
            true
        }
        Verdict::Unknown(why) => {
            println!("{}: not learned in full: {why}", sim.name());
            false
        }
    })
}

/// What the tests exercised of each requirement: the transitions of the
/// elements that meet it that fired. Rules, values and queries are checked
/// after every step, so a requirement they meet is checked on every step.
pub fn coverage(
    model: &Model,
    fired: &BTreeSet<String>,
    ran: &[Ran],
    examples: &[qed_sim::examples::Ran],
) -> Vec<String> {
    let mut out = Vec::new();
    for r in &model.requirements {
        let evidence = qed_review::evidence(model, r);
        let (transitions, every_step) = (evidence.transitions, evidence.every_step);
        let n = transitions.iter().filter(|t| fired.contains(*t)).count();
        let mut parts = Vec::new();
        if !transitions.is_empty() {
            parts.push(format!(
                "{n}/{} of its transitions fired",
                transitions.len()
            ));
            let missed: Vec<String> = transitions
                .iter()
                .filter(|t| !fired.contains(*t))
                .cloned()
                .collect();
            if !missed.is_empty() {
                parts.push(format!("not fired: {}", missed.join(", ")));
            }
        }
        if every_step {
            parts.push("checked after every step".into());
        }
        let checks = ran.iter().filter(|s| s.checking.contains(&r.name));
        let (come, other): (Vec<&Ran>, Vec<&Ran>) =
            checks.partition(|s| s.verdict == Verdict::Holds);
        if !come.is_empty() {
            parts.push(format!("{} of its scenarios came true", come.len()));
        }
        if !other.is_empty() {
            parts.push(format!("{} did not, or was not run", other.len()));
        }
        let checks = examples.iter().filter(|x| x.checking.contains(&r.name));
        for x in checks {
            parts.push(match &x.verdict {
                Verdict::Holds => format!("the examples of {} came true", x.of),
                _ => format!("the examples of {} did not, or were not run", x.of),
            });
        }
        if parts.is_empty() {
            let details = model
                .requirements
                .iter()
                .filter(|c| c.refines.contains(&r.id))
                .count();
            parts.push(if details > 0 {
                format!("through the {details} requirement(s) that detail it")
            } else {
                "nothing in the model meets it yet".into()
            });
        }
        out.push(format!("requirement \"{}\": {}", r.name, parts.join("; ")));
    }
    out
}
