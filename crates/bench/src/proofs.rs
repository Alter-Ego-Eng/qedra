//! `qed-bench proofs`: how much the contracts of the generated code say
//! (roadmap step 62b). Every deliberate fault of `qed_sim::faults`, made in
//! the procedures of a model, goes into the code; the contracts stay those of
//! the model. For each target the benchmark says who finds it:
//!
//! - the C: Frama-C's proof (WP and Alt-Ergo, as `scripts/check-frama-c.sh`
//!   runs it, on the functions the fault changes), and the tests derived
//!   from the model (`qed conform`);
//! - the SystemVerilog: the proof (Yosys, yosys-smtbmc and z3, as
//!   `scripts/check-formal.sh` runs it).
//!
//! A fault that changes nothing a caller can see is proved to change nothing
//! (`qed_sim::equivalence`). Every other one that nobody finds is a hole.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use qed_cartridge_api::procedure::{self, Procedures};
use qed_cartridge_api::{rewrite, targets};
use qed_model::ir::Model;
use qed_model::target::Target;
use qed_sim::equivalence::{Compared, Verdict, compare};
use qed_sim::faults::{Fault, Kind, faults};
use qed_sim::{Limits, Sim, c};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The models whose C `scripts/check-frama-c.sh` proves (all but the locker,
/// whose goals need more time than a fault gets).
const C_MODELS: [&str; 6] = [
    "model/domain/pump.tuml",
    "model/domain/sampler.tuml",
    "model/domain/probe.tuml",
    "model/fixtures/rounds.tuml",
    "model/fixtures/basket.tuml",
    "model/fixtures/pool.tuml",
];

/// The models whose SystemVerilog `scripts/check-formal.sh` proves.
const HARDWARE_MODELS: [&str; 2] = ["model/domain/pump.tuml", "model/domain/sampler.tuml"];

#[derive(Clone)]
struct Options {
    targets: Vec<&'static str>,
    model: Option<String>,
    /// At most this many faults of each kind in each model.
    sample: Option<usize>,
    seed: usize,
    jobs: usize,
    /// How long a prover may take for one goal, in seconds.
    timeout: usize,
    out: Option<String>,
}

pub fn run(args: &[&str]) -> Result<()> {
    if let ["--report", files @ ..] = args {
        return report(files);
    }
    let jobs = std::thread::available_parallelism().map_or(4, usize::from);
    let mut o = Options {
        targets: vec!["c", "hardware"],
        model: None,
        sample: None,
        seed: 1,
        jobs,
        timeout: 15,
        out: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{a} needs a value"));
        match *a {
            "--target" => {
                o.targets = match value()? {
                    "c" => vec!["c"],
                    "hardware" => vec!["hardware"],
                    t => return Err(format!("--target c or hardware, not {t}").into()),
                }
            }
            "--model" => o.model = Some(value()?.to_string()),
            "--sample" => o.sample = Some(value()?.parse()?),
            "--seed" => o.seed = value()?.parse()?,
            "--jobs" => o.jobs = value()?.parse()?,
            "--timeout" => o.timeout = value()?.parse()?,
            "--out" => o.out = Some(value()?.to_string()),
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    let work = std::env::temp_dir().join(format!("qed-proofs-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let (mut found, mut failed) = (Vec::new(), Vec::new());
    for target in &o.targets {
        let models: &[&str] = if *target == "c" {
            &C_MODELS
        } else {
            &HARDWARE_MODELS
        };
        for file in models {
            let name = stem(file);
            if o.model.as_deref().is_some_and(|m| m != name) {
                continue;
            }
            let text = std::fs::read_to_string(file)?;
            let model = qed_model::tuml::parse(&text).map_err(|e| format!("{file}: {e}"))?;
            let model = qed_model::lowering::lower(&model);
            let dir = work.join(format!("{target}-{name}"));
            std::fs::create_dir_all(&dir)?;
            let mine = if *target == "c" {
                on_c(&model, name, &dir, &o)
            } else {
                on_hardware(&model, name, &dir, &o)
            };
            // What one model cannot be tried on does not lose the others.
            match mine {
                Ok(f) => found.extend(f),
                Err(e) => failed.push(e.to_string()),
            }
            if let Some(out) = &o.out {
                std::fs::write(
                    out,
                    serde_json::to_string_pretty(&results(&o, &found))? + "\n",
                )?;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let rows: Vec<Value> = found.iter().map(Found::json).collect();
    println!("{}", table(&rows));
    let holes: Vec<&Found> = found.iter().filter(|f| f.verdict() == "nobody").collect();
    for h in &holes {
        println!("nobody: {}", h.sentence());
    }
    let wrong: Vec<&Found> = found.iter().filter(|f| f.contradiction()).collect();
    for f in &wrong {
        println!("proved to change nothing, but found: {}", f.sentence());
    }
    if !failed.is_empty() {
        return Err(failed.join("\n").into());
    }
    if holes.is_empty() && wrong.is_empty() {
        Ok(())
    } else {
        Err("a fault that changes the behaviour is found by nobody, or one that does not is found by the tests".into())
    }
}

/// What `--out` writes.
fn results(o: &Options, found: &[Found]) -> Value {
    json!({
        "seconds per goal": o.timeout,
        "sample": o.sample,
        "faults": found.iter().map(Found::json).collect::<Vec<_>>(),
    })
}

/// The tables of results written with `--out`, read together.
fn report(files: &[&str]) -> Result<()> {
    let mut all = Vec::new();
    for f in files {
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(f)?)?;
        all.extend(doc["faults"].as_array().cloned().unwrap_or_default());
    }
    println!("{}", table(&all));
    Ok(())
}

pub(crate) fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".tuml").unwrap_or(name)
}

/// Who finds one fault.
struct Found {
    target: &'static str,
    model: String,
    fault: Fault,
    /// What the solver says: the same behaviour, another, or why not known.
    same: Verdict,
    proof: bool,
    /// Whether the derived tests find it; none where there are none.
    tests: Option<bool>,
}

impl Found {
    fn verdict(&self) -> &'static str {
        match (&self.same, self.proof, self.tests) {
            (Verdict::Same, ..) => "no change",
            (_, true, _) => "proof",
            (_, false, Some(true)) => "tests",
            _ => "nobody",
        }
    }

    /// The solver says that nothing changes, and a test shows a change.
    fn contradiction(&self) -> bool {
        self.same == Verdict::Same && self.tests == Some(true)
    }

    fn sentence(&self) -> String {
        let f = &self.fault;
        let unknown = match &self.same {
            Verdict::Unknown(w) => format!(" (whether it changes anything is not known: {w})"),
            _ => String::new(),
        };
        format!(
            "{} {} {}: {}, {}: {}{unknown}",
            self.target,
            self.model,
            f.id,
            f.element,
            f.kind.name(),
            f.what
        )
    }

    fn json(&self) -> Value {
        let f = &self.fault;
        json!({
            "target": self.target,
            "model": self.model,
            "id": f.id,
            "kind": f.kind.name(),
            "element": f.element,
            "what": f.what,
            "behaviour": match &self.same {
                Verdict::Same => "the same",
                Verdict::Differs => "another",
                Verdict::Unknown(_) => "not known",
            },
            "verdict": self.verdict(),
            "found by the proof": self.proof,
            "found by the tests": self.tests,
        })
    }
}

/// The faults to try: all, or as many of each kind as the sample asks for,
/// spread over the list and moved by the seed.
fn chosen(model: &Model, original: &Procedures, o: &Options) -> Vec<Fault> {
    let all = faults(model, original);
    let Some(n) = o.sample else { return all };
    let mut kept = Vec::new();
    for kind in Kind::ALL {
        let mine: Vec<&Fault> = all.iter().filter(|f| f.kind == kind).collect();
        let step = mine.len().div_ceil(n.max(1)).max(1);
        kept.extend(mine.iter().skip(o.seed % step).step_by(step).take(n));
    }
    kept.into_iter().cloned().collect()
}

/// `f` of each item, on `jobs` threads, in the items' order.
fn parallel<T: Sync, R: Send>(jobs: usize, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let work = || {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else {
                    return mine;
                };
                mine.push((i, f(item)));
            }
        };
        let threads: Vec<_> = (0..jobs.max(1)).map(|_| s.spawn(work)).collect();
        let joined = threads.into_iter().map(|t| t.join().expect("a thread"));
        joined.flatten().collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// The procedures of a model for a target, before its rewrites, and the
/// faults made in them.
fn prepared(model: &Model, target: &Target, o: &Options) -> Result<(Procedures, Vec<Fault>)> {
    let original = procedure::transformed(model, target)?;
    let faults = chosen(model, &original, o);
    Ok((original, faults))
}

fn compared(
    model: &Model,
    original: &Procedures,
    faults: &[Fault],
    jobs: usize,
) -> Result<Vec<Compared>> {
    let all = parallel(jobs, faults, |f| compare(model, original, &f.procedures));
    Ok(all
        .into_iter()
        .collect::<std::result::Result<_, String>>()?)
}

fn both(a: &Verdict, b: &Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Differs, _) | (_, Verdict::Differs) => Verdict::Differs,
        (Verdict::Unknown(w), _) | (_, Verdict::Unknown(w)) => Verdict::Unknown(w.clone()),
        _ => Verdict::Same,
    }
}

// ---- The C ---------------------------------------------------------------

fn on_c(model: &Model, name: &str, dir: &Path, o: &Options) -> Result<Vec<Found>> {
    let target = targets::c();
    let (original, faults) = prepared(model, target, o)?;
    let rewritten = |p: &Procedures| rewrite::procedures(model, target, p.clone());
    let source = |p: &Procedures| -> Result<Value> {
        Ok(qed_cartridge_c_embedded::file(
            model,
            &rewritten(p)?,
            Some("source"),
        )?)
    };
    let header = qed_cartridge_c_embedded::file(model, &rewritten(&original)?, None)?;
    let header = qed_cartridge_c_embedded::print(&header)?;
    let clean = source(&original)?;
    let write = |id: &str, file: &Value| -> Result<PathBuf> {
        let at = dir.join(id);
        std::fs::create_dir_all(&at)?;
        std::fs::write(at.join(format!("{name}.h")), &header)?;
        let text = qed_cartridge_c_embedded::print(file)?;
        std::fs::write(at.join(format!("{name}.c")), text)?;
        Ok(at)
    };
    // The code without a fault must be proved in the time the faults get:
    // otherwise a goal that is only slow would count as a fault found.
    // Only the functions some fault changes: the script proves the others.
    write("000", &clean)?;
    let mut plan = vec![("000".to_string(), Vec::new())];
    let ours = functions(&clean);
    let mut generated = Vec::new();
    for r in parallel(o.jobs, &faults, |f| {
        source(&f.procedures).map_err(|e| format!("{}: {e}", f.id))
    }) {
        generated.push(r?);
    }
    for (f, g) in faults.iter().zip(&generated) {
        let (file, changed) = spliced(&clean, g);
        write(&f.id, &file)?;
        if !changed.is_empty() {
            for c in changed.iter().filter(|c| ours.contains(c)) {
                if !plan[0].1.contains(c) {
                    plan[0].1.push(c.clone());
                }
            }
            plan.push((f.id.clone(), changed));
        }
    }
    eprintln!("{name}: {} faults in the C", faults.len());
    let proved = frama_c(dir, name, &plan, o)?;
    if proved.get("000") != Some(&true) {
        let log = std::fs::read_to_string(dir.join("000/log")).unwrap_or_default();
        return Err(format!(
            "{name}: the C without a fault is not proved within {} s a goal:\n{log}",
            o.timeout
        )
        .into());
    }
    let sims = Sim::classes(model)?;
    let tested: Vec<(String, c::Tests)> = sims
        .iter()
        .map(|s| {
            let mut tests = c::tests(s, Limits::default());
            tests.cases.extend(c::rule_cases(s, Limits::default()));
            Ok((c::driver(s, name, &header)?, tests))
        })
        .collect::<std::result::Result<_, String>>()?;
    let failing = |id: &str| -> bool {
        tested.iter().enumerate().any(|(k, (driver, tests))| {
            let work = dir.join(id).join(format!("run{k}"));
            let text = std::fs::read_to_string(dir.join(id).join(format!("{name}.c")));
            let ran = std::fs::create_dir_all(&work)
                .and(text)
                .map_err(|e| e.to_string())
                .and_then(|t| c::compile(&work, &dir.join(id), name, &t, driver))
                .and_then(|exe| c::first_difference(&exe, &tests.cases));
            // Code that does not compile or does not end is found too.
            !matches!(ran, Ok(None))
        })
    };
    if failing("000") {
        return Err(format!("{name}: the C without a fault fails its tests").into());
    }
    let tests = parallel(o.jobs, &faults, |f| failing(&f.id));
    let same = compared(model, &original, &faults, o.jobs)?;
    let all = faults.into_iter().zip(same).zip(tests);
    Ok(all
        .map(|((fault, s), tests)| Found {
            target: "C",
            model: name.to_string(),
            same: both(&both(&s.events, &s.rules), &s.queries),
            proof: proved.get(&fault.id) == Some(&false),
            tests: Some(tests),
            fault,
        })
        .collect())
}

/// The functions of a C file that have a body.
fn functions(file: &Value) -> Vec<String> {
    let items = file["items"].as_array().into_iter().flatten();
    items
        .filter_map(|i| i["Definition"]["function"]["name"].as_str())
        .map(str::to_string)
        .collect()
}

/// The code of one C file with the contracts of another: the functions of
/// `faulty` in the places, under the contracts and among the definitions of
/// `clean`. Also the functions whose code is not the clean one's.
///
/// A helper function (the loop of a sum or of a quantifier) is what its loop
/// computes, and is numbered among its class's: the same loop is the same
/// function whatever its number, and one the clean file does not have comes
/// with its own contract, under a name of its own.
fn spliced(clean: &Value, faulty: &Value) -> (Value, Vec<String>) {
    let list = |f: &Value| f["items"].as_array().cloned().unwrap_or_default();
    let (ours, theirs) = (list(clean), list(faulty));
    let helper = |i: &Value| {
        let f = &i["Definition"]["function"];
        f["static"] == true && !f["comment"].is_null()
    };
    let name = |i: &Value| {
        let f = &i["Definition"]["function"];
        f["name"].as_str().unwrap_or_default().to_string()
    };
    let code = |i: &Value| {
        let f = &i["Definition"]["function"];
        (f["parameters"].clone(), f["body"].clone())
    };
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut extra = Vec::new();
    let mut changed = Vec::new();
    for i in theirs.iter().filter(|i| helper(i)) {
        let i = renamed(i, &names);
        let n = name(&i);
        if let Some(same) = ours.iter().find(|o| helper(o) && code(o) == code(&i)) {
            names.insert(n, name(same));
            continue;
        }
        let new = format!("{n}_fault");
        names.insert(n.clone(), new.clone());
        names.insert(format!("{n}_upto"), format!("{new}_upto"));
        let mine = |l: &&Value| {
            let l = l["LogicDefinition"]["name"].as_str();
            l == Some(n.as_str()) || l == Some(format!("{n}_upto").as_str())
        };
        extra.extend(theirs.iter().filter(mine).map(|l| renamed(l, &names)));
        extra.push(renamed(&i, &names));
        changed.push(new);
    }
    let mut items = Vec::new();
    for o in &ours {
        // The new helpers before the first function that is not one.
        if !extra.is_empty() && !o["Predicate"].is_null() {
            items.append(&mut extra);
        }
        let mut o = o.clone();
        if !o["Definition"].is_null() && !helper(&o) {
            let theirs = theirs.iter().find(|t| name(t) == name(&o) && !helper(t));
            if let Some(t) = theirs.map(|t| renamed(t, &names))
                && code(&t) != code(&o)
            {
                changed.push(name(&o));
                o["Definition"]["function"]["body"] = t["Definition"]["function"]["body"].clone();
            }
        }
        items.push(o);
    }
    let mut file = clean.clone();
    file["items"] = Value::Array(items);
    (file, changed)
}

/// The tree with each text that is one of the names replaced.
fn renamed(v: &Value, names: &BTreeMap<String, String>) -> Value {
    match v {
        Value::String(s) => Value::String(names.get(s).unwrap_or(s).clone()),
        Value::Array(a) => Value::Array(a.iter().map(|x| renamed(x, names)).collect()),
        Value::Object(o) => {
            let fields = o.iter().map(|(k, x)| (k.clone(), renamed(x, names)));
            Value::Object(fields.collect())
        }
        _ => v.clone(),
    }
}

/// Whether Frama-C proves every goal of the functions named in each folder,
/// run as `scripts/check-frama-c.sh` does, several at once.
fn frama_c(
    dir: &Path,
    name: &str,
    plan: &[(String, Vec<String>)],
    o: &Options,
) -> Result<BTreeMap<String, bool>> {
    let lines: Vec<String> = plan
        .iter()
        .map(|(id, f)| format!("{id} {}\n", f.join(",")))
        .collect();
    std::fs::write(dir.join("plan"), lines.concat())?;
    let script = format!(
        "#!/bin/sh\n\
         prove() {{ frama-c -wp -wp-prover alt-ergo -wp-timeout {} -wp-par 4 -wp-cache none \"$@\" 2>&1; }}\n\
         prove -wp-prop=@invariant -wp-fct \"$2\" -cpp-extra-args=\"-I$1\" \"$1/{name}.c\" >\"$1/loops\"\n\
         prove -wp-prop=-@invariant -wp-fct \"$2\" -wp-rte -warn-unsigned-downcast -warn-unsigned-overflow \\\n\
         -cpp-extra-args=\"-I$1\" \"$1/{name}.c\" -then -wp -wp-fct \"$2\" -wp-unalias-vars next >\"$1/log\"\n\
         exit 0\n",
        o.timeout
    );
    std::fs::write(dir.join("prove.sh"), script)?;
    let several = format!("xargs -P {} -L 1 sh ./prove.sh <plan", o.jobs.div_ceil(4));
    let have = Command::new("frama-c").arg("-version").output().is_ok();
    let status = if have {
        Command::new("sh")
            .args(["-c", &several])
            .current_dir(dir)
            .status()?
    } else {
        let image = std::env::var("QED_FRAMA_C_IMAGE")
            .unwrap_or_else(|_| "framac/frama-c:33.0".to_string());
        // The image's user is not this one: the logs are written in folders
        // anyone can write.
        Command::new("chmod")
            .args(["-R", "a+rwX"])
            .arg(dir)
            .status()?;
        Command::new("docker")
            .args(["run", "--rm", "-w", "/w", "-v"])
            .arg(format!("{}:/w", dir.display()))
            .arg(image)
            .args(["sh", "-c"])
            .arg(format!("why3 config detect >/dev/null 2>&1; {several}"))
            .status()?
    };
    if !status.success() {
        return Err("Frama-C did not run".into());
    }
    let mut out = BTreeMap::new();
    for (id, _) in plan {
        let log = std::fs::read_to_string(dir.join(id).join("log"))?;
        let loops = std::fs::read_to_string(dir.join(id).join("loops"))?;
        // A prover that did not run is no fault found.
        let ran = !format!("{log}{loops}").contains("[Failure]");
        let left = unproved(&log).filter(|_| ran);
        let left = left.ok_or_else(|| format!("{name} {id}: Frama-C stopped:\n{loops}{log}"))?;
        // No loop, no goal in the first run.
        out.insert(id.clone(), left + unproved(&loops).unwrap_or(0) == 0);
    }
    Ok(out)
}

/// Whether Frama-C proves every goal of the C in each folder of `dir`, the
/// first of which is the clean code; none where it does not read it.
pub(crate) fn prove_c(
    dir: &Path,
    name: &str,
    folders: &[PathBuf],
    jobs: usize,
) -> Result<Vec<Option<bool>>> {
    let o = Options {
        targets: vec!["c"],
        model: None,
        sample: None,
        seed: 1,
        jobs,
        timeout: 15,
        out: None,
    };
    let source = std::fs::read_to_string(folders[0].join(format!("{name}.c")))?;
    // Every function with a body: its first line ends with `)`.
    let lines: Vec<&str> = source.lines().collect();
    let heads = lines.windows(2).filter(|w| w[1] == "{");
    let functions = heads.filter_map(|w| w[0].split('(').next()?.split([' ', '*']).next_back());
    let functions: Vec<String> = functions.map(str::to_string).collect();
    // Each in a folder of its own, several at once: a text that Frama-C does
    // not read must not end the others.
    let proved = parallel(jobs.div_ceil(4), folders, |f| -> Option<bool> {
        let id = f.file_name()?.to_str()?;
        let own = dir.join(format!("proof-{id}"));
        std::fs::create_dir_all(own.join(id)).ok()?;
        for file in [format!("{name}.c"), format!("{name}.h")] {
            std::fs::copy(f.join(&file), own.join(id).join(&file)).ok()?;
        }
        let o = Options {
            jobs: 4,
            ..o.clone()
        };
        let plan = [(id.to_string(), functions.clone())];
        frama_c(&own, name, &plan, &o).ok()?.get(id).copied()
    });
    Ok(proved)
}

/// Whether the formal check proves the circuit in a folder; none where
/// Yosys does not read it.
pub(crate) fn prove_circuit(dir: &Path, name: &str) -> Result<Option<bool>> {
    for (from, to) in [
        (format!("{name}_pkg.sv"), "0.sv"),
        (format!("{name}.sv"), "1.sv"),
    ] {
        std::fs::copy(dir.join(from), dir.join(to))?;
    }
    Ok(proved_circuit(dir, name, 2, true).ok())
}

/// How many goals are left after the last run: `Proved goals: 41 / 43`.
fn unproved(log: &str) -> Option<i64> {
    let last = log
        .lines()
        .rev()
        .find_map(|l| l.split("Proved goals:").nth(1))?;
    let (proved, all) = last.split_once('/')?;
    Some(all.trim().parse::<i64>().ok()? - proved.trim().parse::<i64>().ok()?)
}

// ---- The SystemVerilog ---------------------------------------------------

fn on_hardware(model: &Model, name: &str, dir: &Path, o: &Options) -> Result<Vec<Found>> {
    let target = targets::systemverilog();
    let (original, faults) = prepared(model, target, o)?;
    let units = |p: &Procedures| -> Result<Vec<Value>> {
        let p = rewrite::procedures(model, target, p.clone())?;
        let design = qed_cartridge_verilog::made(model, &p)?;
        Ok(design["units"].as_array().cloned().unwrap_or_default())
    };
    let clean = units(&original)?;
    let write = |id: &str, units: &[Value]| -> Result<()> {
        let at = dir.join(id);
        std::fs::create_dir_all(&at)?;
        for (k, u) in units.iter().enumerate() {
            let text = qed_cartridge_verilog::print(u)?;
            std::fs::write(at.join(format!("{k}.sv")), text)?;
        }
        Ok(())
    };
    write("000", &clean)?;
    let prove = |id: &str| proved_circuit(&dir.join(id), name, clean.len(), id == "000");
    if !prove("000")? {
        return Err(format!("{name}: the circuit without a fault is not proved").into());
    }
    eprintln!("{name}: {} faults in the SystemVerilog", faults.len());
    let done = parallel(o.jobs, &faults, |f| -> std::result::Result<bool, String> {
        let faulty = units(&f.procedures).map_err(|e| format!("{}: {e}", f.id))?;
        let units: Vec<Value> = clean
            .iter()
            .zip(&faulty)
            .map(|(c, f)| judged(c, f))
            .collect();
        write(&f.id, &units).map_err(|e| e.to_string())?;
        prove(&f.id).map_err(|e| format!("{}: {e}", f.id))
    });
    let same = compared(model, &original, &faults, o.jobs)?;
    let mut out = Vec::new();
    for ((fault, s), proved) in faults.into_iter().zip(same).zip(done) {
        out.push(Found {
            target: "SystemVerilog",
            model: name.to_string(),
            // A circuit has no function that checks the rules.
            same: both(&s.events, &s.queries),
            proof: !proved?,
            tests: None,
            fault,
        });
    }
    Ok(out)
}

/// A module with the logic of `faulty` and the formal section of `clean`.
fn judged(clean: &Value, faulty: &Value) -> Value {
    let items = |u: &Value| u["Module"]["items"].as_array().cloned();
    let (Some(ours), Some(theirs)) = (items(clean), items(faulty)) else {
        return clean.clone();
    };
    let formal = |items: &[Value]| {
        items.iter().position(|i| {
            i["CommentLine"]["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("Formal verification"))
        })
    };
    let (Some(o), Some(t)) = (formal(&ours), formal(&theirs)) else {
        return clean.clone();
    };
    let mut out = clean.clone();
    out["Module"]["items"] = theirs[..t].iter().chain(&ours[o..]).cloned().collect();
    out
}

/// Whether the assertions of a circuit are proved: one step from any
/// registers that keep them (induction), and, asked for, from reset (base
/// case). A fault needs only the first: every run starts in a cycle of
/// reset, where nothing is asserted, and what follows is one step from it.
fn proved_circuit(dir: &Path, top: &str, files: usize, base: bool) -> Result<bool> {
    let files: Vec<String> = (0..files).map(|k| format!("{k}.sv")).collect();
    let script = format!(
        "read_verilog -sv -formal -DFORMAL {}; prep -top {top}; async2sync; dffunmap; write_smt2 -wires c.smt2",
        files.join(" ")
    );
    let out = Command::new("yosys")
        .args(["-q", "-p", &script])
        .current_dir(dir)
        .output()?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).to_string();
        return Err(format!("yosys: {why}").into());
    }
    let solver = std::env::var("QED_SMT_SOLVER").unwrap_or_else(|_| "z3".into());
    let modes = [&["-i", "-t", "1"][..], &["--presat", "-t", "2"]];
    for mode in modes.iter().take(1 + usize::from(base)) {
        let out = Command::new("yosys-smtbmc")
            .args(["-s", &solver])
            .args(*mode)
            .arg("c.smt2")
            .current_dir(dir)
            .output()?;
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        if said.contains("Status: PASSED") {
            continue;
        }
        if said.contains("Status: FAILED") {
            return Ok(false);
        }
        return Err(format!("yosys-smtbmc: {said}").into());
    }
    Ok(true)
}

// ---- The table -----------------------------------------------------------

/// The faults by target and kind, then by target and model, from the rows
/// `--out` writes.
fn table(found: &[Value]) -> String {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
    let models: Vec<&str> = C_MODELS.iter().map(|m| stem(m)).collect();
    let mut out = String::new();
    for (title, key, order) in [("Kind of fault", "kind", kinds), ("Model", "model", models)] {
        out.push_str(&format!(
            "| Target | {title} | Faults | No change | Found by the proof | Of these, by the tests too | Found only by the tests | Found by nobody |\n| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n"
        ));
        for target in ["C", "SystemVerilog"] {
            for k in order.iter().map(Some).chain([None]) {
                let mine: Vec<&Value> = found
                    .iter()
                    .filter(|f| f["target"] == target && k.is_none_or(|k| f[key] == **k))
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                let n = |v: &str| mine.iter().filter(|f| f["verdict"] == v).count();
                let two = |f: &&&Value| f["verdict"] == "proof" && f["found by the tests"] == true;
                // No tests are derived for the circuit.
                let tests = if target == "C" {
                    let both = mine.iter().filter(two).count();
                    format!("{both} | {}", n("tests"))
                } else {
                    "— | —".into()
                };
                out.push_str(&format!(
                    "| {target} | {} | {} | {} | {} | {tests} | {} |\n",
                    k.map_or("**all**", |k| k),
                    mine.len(),
                    n("no change"),
                    n("proof"),
                    n("nobody"),
                ));
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_run_counts() {
        let log = "[wp] Proved goals:  41 / 43\n...\n[wp] Proved goals:   2 / 2\n";
        assert_eq!(unproved(log), Some(0));
        assert_eq!(unproved("[wp] Proved goals:  41 / 43\n"), Some(2));
        assert_eq!(unproved("aborted"), None);
    }

    /// Every fault gives C with the clean contracts, and only the functions
    /// it touches are other code.
    #[test]
    fn faults_go_into_the_code_not_the_contracts() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let text = std::fs::read_to_string(format!("{root}model/domain/sampler.tuml")).unwrap();
        let model = qed_model::tuml::parse(&text).unwrap();
        let target = targets::c();
        let original = procedure::transformed(&model, target).unwrap();
        let source = |p: &Procedures| {
            let p = rewrite::procedures(&model, target, p.clone()).unwrap();
            qed_cartridge_c_embedded::file(&model, &p, Some("source")).unwrap()
        };
        let clean = source(&original);
        let contracts = |f: &Value| -> Vec<Value> {
            let items = f["items"].as_array().unwrap().iter();
            items
                .filter(|i| {
                    let n = i["Definition"]["function"]["name"].as_str();
                    n.is_some_and(|n| !n.ends_with("_fault"))
                })
                .map(|i| i["Definition"]["function"]["contract"].clone())
                .collect()
        };
        let all = faults(&model, &original);
        assert!(all.len() > 60, "{}", all.len());
        for f in all.iter().step_by(7) {
            let (file, changed) = spliced(&clean, &source(&f.procedures));
            assert_eq!(contracts(&file), contracts(&clean), "{}", f.what);
            assert!(!changed.is_empty(), "{}: {}", f.element, f.what);
        }
        // The condition of `check` negated: a quantifier the clean file does
        // not have keeps its own contract.
        let (same, none) = spliced(&clean, &clean);
        assert_eq!(same, clean);
        assert_eq!(none, Vec::<String>::new());
    }
}
