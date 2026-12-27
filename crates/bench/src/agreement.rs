//! `qed-bench agreement`: what the proof that the generated code does what
//! the model says (`qed agree`, roadmap step 62c) finds, and whether its
//! answers hold against those of others. Three lists of mistakes:
//!
//! - `faults`: the deliberate faults of `qed_sim::faults`, made in the
//!   procedures before they are printed. The proof must refuse exactly those
//!   that another proof, on the procedures alone, says change something;
//! - `slips`: mistakes made at one place of the printed text
//!   (`qed_sim::agreement::slips`). None that the proof accepts may be shown
//!   by a test derived from the model;
//! - `habits`: mistakes a wrong printer would make everywhere, in the code
//!   and in its contracts: here the proof of one target alone (Frama-C, or
//!   the formal check of the circuit) is run beside it.
//!
//! An answer that contradicts another, or a mistake with no answer, fails
//! the run.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qed_cartridge_api::procedure::Procedures;
use qed_cartridge_api::{rewrite, targets};
use qed_model::ir::Model;
use qed_sim::agreement::slips::{self, KINDS, Language};
use qed_sim::agreement::{self, Code, Limits, Outcome, parallel};
use qed_sim::equivalence::{Verdict, compare};
use qed_sim::faults::{Kind, faults};
use qed_sim::{Sim, c};
use serde_json::{Value, json};

use crate::proofs::{prove_c, prove_circuit, stem};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const PARTS: [&str; 3] = ["faults", "slips", "habits"];

/// The models each part is tried on.
fn models(part: &str, language: Language) -> &'static [&'static str] {
    match (part, language) {
        ("faults", Language::C) => &[
            "model/domain/pump.tuml",
            "model/domain/sampler.tuml",
            "model/domain/probe.tuml",
            "model/fixtures/rounds.tuml",
            "model/fixtures/basket.tuml",
            "model/fixtures/pool.tuml",
            "model/fixtures/governor.tuml",
        ],
        ("faults", Language::SystemVerilog) => &[
            "model/domain/pump.tuml",
            "model/domain/sampler.tuml",
            "model/fixtures/governor.tuml",
        ],
        ("slips", Language::C) => &[
            "model/domain/pump.tuml",
            "model/domain/probe.tuml",
            "model/fixtures/governor.tuml",
        ],
        ("slips", Language::SystemVerilog) => {
            &["model/domain/pump.tuml", "model/fixtures/governor.tuml"]
        }
        _ => &["model/domain/pump.tuml"],
    }
}

struct Options {
    parts: Vec<&'static str>,
    languages: Vec<Language>,
    model: Option<String>,
    /// At most this many mistakes of each kind in each model.
    sample: Option<usize>,
    seed: usize,
    jobs: usize,
    out: Option<String>,
}

pub fn run(args: &[&str]) -> Result<()> {
    if let ["--report", files @ ..] = args {
        let mut all = Vec::new();
        for f in files {
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(f)?)?;
            all.extend(doc["mistakes"].as_array().cloned().unwrap_or_default());
        }
        println!("{}", table(&all));
        return Ok(());
    }
    let mut o = Options {
        parts: PARTS.to_vec(),
        languages: vec![Language::C, Language::SystemVerilog],
        model: None,
        sample: None,
        seed: 1,
        jobs: Limits::default().jobs,
        out: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{a} needs a value"));
        match *a {
            "--part" => {
                let v = value()?;
                let part = PARTS.iter().find(|p| **p == v);
                o.parts = vec![part.ok_or("--part faults, slips or habits")?];
            }
            "--target" => {
                o.languages = match value()? {
                    "c" => vec![Language::C],
                    "hardware" => vec![Language::SystemVerilog],
                    t => return Err(format!("--target c or hardware, not {t}").into()),
                }
            }
            "--model" => o.model = Some(value()?.to_string()),
            "--sample" => o.sample = Some(value()?.parse()?),
            "--seed" => o.seed = value()?.parse()?,
            "--jobs" => o.jobs = value()?.parse()?,
            "--out" => o.out = Some(value()?.to_string()),
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    let work = std::env::temp_dir().join(format!("qed-agreement-{}", std::process::id()));
    let mut rows = Vec::new();
    for part in &o.parts {
        for language in &o.languages {
            for file in models(part, *language) {
                let name = stem(file);
                if o.model.as_deref().is_some_and(|m| m != name) {
                    continue;
                }
                let text = std::fs::read_to_string(file)?;
                let model = qed_model::tuml::parse(&text).map_err(|e| format!("{file}: {e}"))?;
                let model = qed_model::lowering::lower(&model);
                let dir = work.join(format!("{part}-{}-{name}", folder(*language)));
                let trial = Trial::new(&model, name, *language, dir)?;
                let found = trial.part(part, &o);
                let _ = std::fs::remove_dir_all(&trial.dir);
                let found = found?;
                eprintln!("{part} {} {name}: {}", folder(*language), found.len());
                rows.extend(found);
                if let Some(out) = &o.out {
                    let doc = json!({"sample": o.sample, "mistakes": rows});
                    std::fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
                }
            }
        }
    }
    println!("{}", table(&rows));
    let wrong: Vec<&Value> = rows
        .iter()
        .filter(|r| r["contradiction"] == true || r["agreement"] == "no answer")
        .collect();
    for w in &wrong {
        println!("{w}");
    }
    if rows.is_empty() {
        return Err("nothing was tried".into());
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err("an answer of the proof is contradicted, or missing".into())
    }
}

fn folder(l: Language) -> &'static str {
    match l {
        Language::C => "c",
        Language::SystemVerilog => "hardware",
    }
}

fn title(l: Language) -> &'static str {
    match l {
        Language::C => "C",
        Language::SystemVerilog => "SystemVerilog",
    }
}

/// The files of a target, by name.
type Files = BTreeMap<String, String>;

/// The driver of the tests of a class, and the tests.
type Tests = (String, Vec<(String, Vec<String>)>);

/// One model in one language.
struct Trial<'a> {
    model: &'a Model,
    name: &'a str,
    language: Language,
    dir: PathBuf,
    original: Procedures,
    clean: Files,
}

impl<'a> Trial<'a> {
    fn new(model: &'a Model, name: &'a str, language: Language, dir: PathBuf) -> Result<Self> {
        let original = agreement::procedures(model)?;
        let mut t = Trial {
            model,
            name,
            language,
            dir,
            original,
            clean: Files::new(),
        };
        t.clean = t.printed(&t.original)?;
        let at = t.written("clean", &t.clean)?;
        // The judge must accept the code without a mistake.
        for r in agreement::agree(model, &t.code(at), &Limits::default())? {
            if !r.proved() {
                return Err(format!("{name}: the code without a mistake is not proved").into());
            }
        }
        Ok(t)
    }

    fn printed(&self, p: &Procedures) -> Result<Files> {
        let (name, model) = (self.name, self.model);
        let mut out = Files::new();
        match self.language {
            Language::C => {
                let p = rewrite::procedures(model, targets::c(), p.clone())?;
                let header = qed_cartridge_c_embedded::file(model, &p, None)?;
                let source = qed_cartridge_c_embedded::file(model, &p, Some("source"))?;
                out.insert(
                    format!("{name}.h"),
                    qed_cartridge_c_embedded::print(&header)?,
                );
                out.insert(
                    format!("{name}.c"),
                    qed_cartridge_c_embedded::print(&source)?,
                );
            }
            Language::SystemVerilog => {
                let p = rewrite::procedures(model, targets::systemverilog(), p.clone())?;
                let design = qed_cartridge_verilog::made(model, &p)?;
                for unit in design["units"].as_array().into_iter().flatten() {
                    let file = match unit["Module"]["name"].as_str() {
                        Some(module) => format!("{module}.sv"),
                        None => format!("{name}_pkg.sv"),
                    };
                    out.insert(file, qed_cartridge_verilog::print(unit)?);
                }
            }
        }
        Ok(out)
    }

    fn written(&self, id: &str, files: &Files) -> Result<PathBuf> {
        let at = self.dir.join(id);
        std::fs::create_dir_all(&at)?;
        for (file, text) in files {
            std::fs::write(at.join(file), text)?;
        }
        Ok(at)
    }

    fn code(&self, dir: PathBuf) -> Code {
        match self.language {
            Language::C => Code::C(dir),
            Language::SystemVerilog => Code::SystemVerilog(dir),
        }
    }

    /// `refused`, `accepted`, `not read` (a tool refuses the text before
    /// any question) or `no answer`, and why for the last two.
    fn judged(&self, dir: &Path) -> (&'static str, String) {
        let limits = Limits {
            jobs: 1,
            covers: false,
            first: true,
            ..Limits::default()
        };
        let reports = match agreement::agree(self.model, &self.code(dir.to_path_buf()), &limits) {
            Ok(r) => r,
            Err(why) => return ("not read", why.chars().take(400).collect()),
        };
        let claims = || reports.iter().flat_map(|r| &r.claims);
        if claims().any(|c| matches!(c.outcome, Outcome::Differs(_))) {
            ("refused", String::new())
        } else if claims().all(|c| c.outcome == Outcome::Proved) {
            ("accepted", String::new())
        } else {
            let mut whys = claims().filter_map(|c| match &c.outcome {
                Outcome::Unknown(why) => Some(format!("{}: {why}", c.what)),
                _ => None,
            });
            ("no answer", whys.next().unwrap_or_default())
        }
    }

    fn part(&self, part: &str, o: &Options) -> Result<Vec<Value>> {
        match part {
            "faults" => self.faults(o),
            "slips" => self.slips(o),
            _ => self.habits(o),
        }
    }

    fn row(
        &self,
        part: &str,
        kind: &str,
        place: &str,
        what: &str,
        judged: &(&str, String),
    ) -> Value {
        json!({
            "part": part,
            "target": title(self.language),
            "model": self.name,
            "kind": kind,
            "place": place,
            "what": what,
            "agreement": judged.0,
            "why": judged.1,
            "contradiction": false,
        })
    }

    fn faults(&self, o: &Options) -> Result<Vec<Value>> {
        let all = faults(self.model, &self.original);
        let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
        let all = sampled(all, &kinds, |f| f.kind.name(), o);
        let rows = parallel(o.jobs, &all, |f| -> std::result::Result<Value, String> {
            let files = self.printed(&f.procedures).map_err(|e| e.to_string())?;
            let at = self.written(&f.id, &files).map_err(|e| e.to_string())?;
            let judged = self.judged(&at);
            let c = compare(self.model, &self.original, &f.procedures)?;
            // A circuit has no function that checks the rules.
            let mut parts = vec![&c.events, &c.queries];
            if self.language == Language::C {
                parts.push(&c.rules);
            }
            let other = if parts.contains(&&Verdict::Differs) {
                "another"
            } else if parts.iter().all(|v| **v == Verdict::Same) {
                "the same"
            } else {
                "not known"
            };
            let mut row = self.row("faults", f.kind.name(), &f.element, &f.what, &judged);
            row["behaviour"] = json!(other);
            row["contradiction"] = json!(
                // Code made from procedures is read.
                judged.0 == "not read"
                    || (judged.0 == "accepted" && other == "another")
                    || (judged.0 == "refused" && other == "the same")
            );
            Ok(row)
        });
        Ok(rows.into_iter().collect::<std::result::Result<_, _>>()?)
    }

    /// The driver of the tests derived from each class, and the tests.
    fn tests(&self) -> Result<Vec<Tests>> {
        if self.language != Language::C {
            return Ok(Vec::new());
        }
        let header = &self.clean[&format!("{}.h", self.name)];
        let limits = qed_sim::Limits::default();
        let mut out = Vec::new();
        for s in &Sim::classes(self.model)? {
            let mut cases = c::tests(s, limits).cases;
            cases.extend(c::rule_cases(s, limits));
            out.push((c::driver(s, self.name, header)?, cases));
        }
        Ok(out)
    }

    /// Whether a test shows the C in a folder not to do what the model says.
    fn shown(&self, at: &Path, files: &Files, tests: &[Tests]) -> bool {
        tests.iter().any(|(driver, cases)| {
            let run = at.join("run");
            let source = &files[&format!("{}.c", self.name)];
            let ran = std::fs::create_dir_all(&run)
                .map_err(|e| e.to_string())
                .and_then(|()| c::compile(&run, at, self.name, source, driver))
                .and_then(|exe| c::first_difference(&exe, cases));
            // Code that does not end is found too.
            !matches!(ran, Ok(None))
        })
    }

    fn slips(&self, o: &Options) -> Result<Vec<Value>> {
        let tests = self.tests()?;
        // The tests must pass on the code without a mistake.
        if self.shown(&self.dir.join("clean"), &self.clean, &tests) {
            return Err(format!("{}: the C without a mistake fails its tests", self.name).into());
        }
        let enumerations = match self.language {
            Language::C => format!("{}.h", self.name),
            Language::SystemVerilog => format!("{}_pkg.sv", self.name),
        };
        let mut all = Vec::new();
        for (file, text) in &self.clean {
            let made = slips::slips(text, &self.clean[&enumerations], self.language);
            all.extend(made.into_iter().map(|s| (file.clone(), s)));
        }
        let all = sampled(all, &KINDS, |(_, s)| s.kind, o);
        let numbered: Vec<_> = all.into_iter().enumerate().collect();
        let rows = parallel(o.jobs, &numbered, |(i, (file, s))| {
            let mut files = self.clean.clone();
            files.insert(file.clone(), s.text.clone());
            let id = format!("slip{i}");
            let at = self.written(&id, &files).map_err(|e| e.to_string())?;
            let judged = self.judged(&at);
            let place = format!("{file}:{}", s.line);
            let mut row = self.row("slips", s.kind, &place, &s.what, &judged);
            if !tests.is_empty() && judged.0 != "not read" {
                let shown = self.shown(&at, &files, &tests);
                row["found by the tests"] = json!(shown);
                row["contradiction"] = json!(shown && judged.0 == "accepted");
            }
            let _ = std::fs::remove_dir_all(&at);
            Ok::<_, String>(row)
        });
        Ok(rows.into_iter().collect::<std::result::Result<_, _>>()?)
    }

    fn habits(&self, o: &Options) -> Result<Vec<Value>> {
        let main = match self.language {
            Language::C => format!("{}.c", self.name),
            Language::SystemVerilog => format!("{}.sv", self.name),
        };
        let made = slips::habits(&self.clean[&main], self.language);
        let mut at = vec![self.written("000", &self.clean)?];
        for (i, s) in made.iter().enumerate() {
            let mut files = self.clean.clone();
            files.insert(main.clone(), s.text.clone());
            at.push(self.written(&format!("habit{i}"), &files)?);
        }
        let judged = parallel(o.jobs, &at[1..], |d| self.judged(d));
        let alone: Vec<Option<bool>> = match self.language {
            Language::C => prove_c(&self.dir, self.name, &at, o.jobs)?,
            Language::SystemVerilog => {
                parallel(o.jobs, &at, |d| prove_circuit(d, self.name).unwrap_or(None))
            }
        };
        if alone[0] != Some(true) {
            return Err(format!(
                "{}: its own proof does not accept the clean code",
                self.name
            )
            .into());
        }
        let rows = made.iter().zip(judged).zip(&alone[1..]);
        let rows = rows.map(|((s, judged), alone)| {
            let mut row = self.row("habits", s.kind, "everywhere", &s.what, &judged);
            row["proof of the target alone"] = json!(match alone {
                Some(true) => "accepted",
                Some(false) => "refused",
                None => "not read",
            });
            row
        });
        Ok(rows.collect())
    }
}

/// As many of each kind as the sample asks for, spread over the list and
/// moved by the seed.
fn sampled<T>(all: Vec<T>, kinds: &[&str], kind: impl Fn(&T) -> &str, o: &Options) -> Vec<T> {
    let Some(n) = o.sample else { return all };
    let mut keep = vec![false; all.len()];
    for k in kinds {
        let mine: Vec<usize> = (0..all.len()).filter(|i| kind(&all[*i]) == *k).collect();
        let step = mine.len().div_ceil(n.max(1)).max(1);
        for i in mine.iter().skip(o.seed % step).step_by(step).take(n) {
            keep[*i] = true;
        }
    }
    let kept = all.into_iter().zip(keep).filter(|(_, k)| *k);
    kept.map(|(x, _)| x).collect()
}

fn table(rows: &[Value]) -> String {
    let count =
        |of: &[&Value], key: &str, value: &Value| of.iter().filter(|r| r[key] == *value).count();
    let mut out = String::new();
    for (part, last) in [
        ("faults", "Proved another way to change nothing"),
        ("slips", "Refused, and no test shows it"),
    ] {
        let mine: Vec<&Value> = rows.iter().filter(|r| r["part"] == part).collect();
        if mine.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "| {} | Target | Kind | Tried | Not read | Refused | Accepted | No answer | {last} |\n| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
            if part == "faults" { "Faults" } else { "Slips" }
        ));
        for target in ["C", "SystemVerilog"] {
            let of: Vec<&Value> = mine
                .iter()
                .copied()
                .filter(|r| r["target"] == target)
                .collect();
            let mut kinds: Vec<&str> = Vec::new();
            for r in &of {
                let k = r["kind"].as_str().unwrap_or("");
                if !kinds.contains(&k) {
                    kinds.push(k);
                }
            }
            kinds.sort_unstable();
            for k in kinds.iter().map(|k| Some(*k)).chain([None]) {
                let these: Vec<&Value> = of
                    .iter()
                    .copied()
                    .filter(|r| k.is_none_or(|k| r["kind"] == k))
                    .collect();
                if these.is_empty() {
                    continue;
                }
                let n = |v: &str| count(&these, "agreement", &json!(v));
                let extra = if part == "faults" {
                    count(&these, "behaviour", &json!("the same")).to_string()
                } else if target == "C" {
                    let refused = these.iter().filter(|r| r["agreement"] == "refused");
                    let unseen = refused.filter(|r| r["found by the tests"] == false);
                    unseen.count().to_string()
                } else {
                    "—".into()
                };
                out.push_str(&format!(
                    "| | {target} | {} | {} | {} | {} | {} | {} | {extra} |\n",
                    k.unwrap_or("**all**"),
                    these.len(),
                    n("not read"),
                    n("refused"),
                    n("accepted"),
                    n("no answer"),
                ));
            }
        }
        out.push('\n');
    }
    let habits: Vec<&Value> = rows.iter().filter(|r| r["part"] == "habits").collect();
    if !habits.is_empty() {
        out.push_str("| Target | What the printer does wrong, everywhere | The proof of the target alone | The agreement |\n| --- | --- | --- | --- |\n");
        let text = |r: &Value, k: &str| r[k].as_str().unwrap_or("").replace('|', "\\|");
        for r in habits {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                text(r, "target"),
                text(r, "what"),
                text(r, "proof of the target alone"),
                text(r, "agreement")
            ));
        }
    }
    out
}
