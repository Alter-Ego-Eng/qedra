//! `qed-bench`: runs a suite of change tasks through `qed change` and measures
//! each run (docs/benchmarks/plan.md).
//!
//! ```text
//! qed-bench run SUITE.toml --source replay|command:CMD [--runs N] [--rounds K] --out RESULTS.json
//! qed-bench report RESULTS.json...
//! ```
//!
//! A run is one `qed change` session. Its transcript gives the rounds, their
//! outcomes (invalid: the patch does not follow the grammar; rejected: the
//! gate refuses the model), the rules broken and the tokens used; then the
//! hidden acceptance checks of the task run on the resulting model: the
//! elements it must have, and the profiles it must generate, twice, to
//! identical files.
//!
//! The `replay` source replays the patches recorded in the task's session
//! directory: it measures the harness, not a model, and costs nothing. A
//! `command:` source runs any LLM client through `qed change --command`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Suite {
    name: String,
    task: Vec<Task>,
}

/// A change task with its hidden acceptance checks.
#[derive(Deserialize)]
struct Task {
    id: String,
    model: String,
    request: String,
    /// The session directory with the recorded patches (`round-N.tpatch`).
    replay: Option<String>,
    /// Whether the change should be accepted (false: a task the gate must
    /// refuse, measuring how the loop ends).
    #[serde(default = "yes")]
    expect_accepted: bool,
    /// Elements the result must have, by IR id (`Pump.Therapy`, `Pump.dose`).
    #[serde(default)]
    expect_elements: Vec<String>,
    /// Events the result must handle, by name.
    #[serde(default)]
    expect_events: Vec<String>,
    /// Profiles the result must generate, deterministically.
    #[serde(default)]
    generate: Vec<String>,
}

fn yes() -> bool {
    true
}

/// The measures of one run.
#[derive(Serialize, Deserialize, Clone)]
struct Run {
    task: String,
    run: u32,
    accepted: bool,
    /// Rounds used (until accepted, or all of them).
    rounds: u32,
    /// Rounds whose patch did not follow the grammar or did not apply.
    invalid_rounds: u32,
    /// Rounds whose model the gate refused.
    rejected_rounds: u32,
    /// Gate rules broken, over all rounds.
    rules_broken: u32,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    /// Lines of the accepted patch.
    patch_lines: u32,
    /// Lines of the model that changed (added plus removed).
    diff_lines: u32,
    /// The hidden checks passed (for a task that must be refused: it was).
    passed: bool,
    /// Every generated profile was identical over two generations.
    deterministic: bool,
    /// Why the checks failed, if they did.
    failures: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Results {
    suite: String,
    source: String,
    runs: Vec<Run>,
}

fn qed() -> PathBuf {
    std::env::var_os("QED").map_or_else(|| "target/debug/qed".into(), PathBuf::from)
}

mod agreement;
mod faults;
mod gate;
mod phrases;
mod proofs;
mod speed;
mod swe;

/// `qed-bench faults [--seed N] [--per N] [--out FILE]`: the fault-injection
/// benchmark over `model/domain/*.tuml` (no LLM).
/// The domain models, sorted by path.
fn domain_models() -> Result<Vec<(String, String)>> {
    let mut paths: Vec<_> = std::fs::read_dir("model/domain")?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| Ok((p.display().to_string(), std::fs::read_to_string(&p)?)))
        .collect()
}

fn speed_cmd(args: &[&str]) -> Result<()> {
    let (mut qed, mut runs, mut out, mut md) =
        ("target/release/qed".to_string(), 7usize, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--qed" => qed = (*it.next().ok_or("--qed PATH")?).to_string(),
            "--runs" => runs = it.next().ok_or("--runs N")?.parse()?,
            "--out" => out = Some(*it.next().ok_or("--out FILE")?),
            "--markdown" => md = true,
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let mut models: Vec<String> = domain_models()?.into_iter().map(|m| m.0).collect();
    models.push("model/self/qed.tuml".into());
    let results = speed::run(&qed, &models, runs)?;
    let text = if md {
        speed::markdown(&results)
    } else {
        serde_json::to_string_pretty(&results)? + "\n"
    };
    match out {
        Some(f) => std::fs::write(f, text)?,
        None => print!("{text}"),
    }
    Ok(())
}

fn gate_cmd(args: &[&str]) -> Result<()> {
    let (mut qed, mut out) = ("target/debug/qed".to_string(), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--qed" => qed = (*it.next().ok_or("--qed PATH")?).to_string(),
            "--out" => out = Some(*it.next().ok_or("--out FILE")?),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let work = std::env::temp_dir().join(format!("qed-bench-gate-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let results = gate::run(&qed, &domain_models()?, &work);
    let _ = std::fs::remove_dir_all(&work);
    let mut results = results?;
    let samples = results["samples"].take();
    results["samples"] = Value::Array(Vec::new());
    let head = serde_json::to_string_pretty(&results)?;
    let lines: Vec<String> = samples
        .as_array()
        .into_iter()
        .flatten()
        .map(serde_json::to_string)
        .collect::<std::result::Result<_, _>>()?;
    let text = head.replacen(
        "\"samples\": []",
        &format!("\"samples\": [\n    {}\n  ]", lines.join(",\n    ")),
        1,
    );
    match out {
        Some(f) => std::fs::write(f, text + "\n")?,
        None => println!("{text}"),
    }
    Ok(())
}

fn faults_cmd(args: &[&str]) -> Result<()> {
    let (mut seed, mut per, mut out) = (1u64, 40usize, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--seed" => seed = it.next().ok_or("--seed N")?.parse()?,
            "--per" => per = it.next().ok_or("--per N")?.parse()?,
            "--out" => out = Some(*it.next().ok_or("--out FILE")?),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let mut models = Vec::new();
    let mut paths: Vec<_> = std::fs::read_dir("model/domain")?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
        .collect();
    paths.sort();
    for p in paths {
        models.push((p.display().to_string(), std::fs::read_to_string(&p)?));
    }
    let mut results = faults::run(&models, seed, per, &[1, 2, 3, 5]);
    // The summary pretty-printed; the samples one per line (small diffs).
    let samples = results["samples"].take();
    results["samples"] = Value::Array(Vec::new());
    let head = serde_json::to_string_pretty(&results)?;
    let lines: Vec<String> = samples
        .as_array()
        .into_iter()
        .flatten()
        .map(serde_json::to_string)
        .collect::<std::result::Result<_, _>>()?;
    let text = format!(
        "{}\n",
        head.replace(
            "\"samples\": []",
            &format!("\"samples\": [\n    {}\n  ]", lines.join(",\n    "))
        )
    );
    match out {
        Some(f) => std::fs::write(f, &text)?,
        None => print!("{text}"),
    }
    for row in results["summary"].as_array().into_iter().flatten() {
        eprintln!("{row}");
    }
    Ok(())
}

/// `qed-bench phrases [--out FILE]`: the phrases benchmark (step 37e),
/// summary pretty-printed, one sample per line.
fn phrases_cmd(args: &[&str]) -> Result<()> {
    let out = match args {
        [] => None,
        ["--out", f] => Some(*f),
        _ => return Err("usage: qed-bench phrases [--out FILE]".into()),
    };
    let mut results = phrases::run(
        &std::fs::read_to_string("bench/phrases/homes.tuml")?,
        &std::fs::read_to_string("bench/phrases/cases.toml")?,
    )?;
    let samples = results["samples"].take();
    results["samples"] = Value::Array(Vec::new());
    let head = serde_json::to_string_pretty(&results)?;
    let lines: Vec<String> = samples
        .as_array()
        .into_iter()
        .flatten()
        .map(serde_json::to_string)
        .collect::<std::result::Result<_, _>>()?;
    let text = head.replacen(
        "\"samples\": []",
        &format!("\"samples\": [\n    {}\n  ]", lines.join(",\n    ")),
        1,
    );
    match out {
        Some(f) => std::fs::write(f, text + "\n")?,
        None => println!("{text}"),
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match args.as_slice() {
        ["run", suite, rest @ ..] => run(suite, rest),
        ["report", files @ ..] if !files.is_empty() => report(files),
        ["faults", rest @ ..] => faults_cmd(rest),
        ["gate", rest @ ..] => gate_cmd(rest),
        ["speed", rest @ ..] => speed_cmd(rest),
        ["phrases", rest @ ..] => phrases_cmd(rest),
        ["agreement", rest @ ..] => agreement::run(rest),
        ["proofs", rest @ ..] => proofs::run(rest),
        ["swe", rest @ ..] => swe::run(rest).map_err(|e| e.to_string().into()),
        _ => Err(
            "usage: qed-bench run SUITE.toml --source replay|command:CMD [--runs N] \
                  [--rounds K] --out RESULTS.json\n       qed-bench report RESULTS.json...\n       \
                  qed-bench faults [--seed N] [--per N] [--out FILE]\n       \
                  qed-bench gate [--qed PATH] [--out FILE]\n       \
                  qed-bench speed [--qed PATH] [--runs N] [--out FILE] [--markdown]\n       \
                  qed-bench phrases [--out FILE]\n       \
                  qed-bench agreement [--part faults|slips|habits] [--target c|hardware] [--model NAME] [--sample N] [--seed N] [--jobs N] [--out FILE] | --report FILE...\n       \
                  qed-bench proofs [--target c|hardware] [--model NAME] [--sample N] [--seed N] [--jobs N] [--timeout S] [--out FILE] | --report FILE...\n       \
                  qed-bench swe TASKS.jsonl --repos DIR [--split dev|test] [--only REPO] [--limit N] --out FILE"
                .into(),
        ),
    };
    if let Err(e) = r {
        eprintln!("qed-bench: {e}");
        std::process::exit(2);
    }
}

fn run(suite_file: &str, args: &[&str]) -> Result<()> {
    let (mut source, mut runs, mut rounds, mut out) = (None, 1u32, 3u32, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().copied().ok_or(format!("{a} needs a value"));
        match *a {
            "--source" => source = Some(value()?.to_string()),
            "--runs" => runs = value()?.parse()?,
            "--rounds" => rounds = value()?.parse()?,
            "--out" => out = Some(value()?.to_string()),
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    let source = source.ok_or("--source is required")?;
    let out = out.ok_or("--out is required")?;
    let suite: Suite = toml::from_str(&std::fs::read_to_string(suite_file)?)?;
    let work = std::env::temp_dir().join(format!("qed-bench-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let mut results = Results {
        suite: suite.name.clone(),
        source: source.clone(),
        runs: Vec::new(),
    };
    for task in &suite.task {
        for n in 1..=runs {
            let r = run_task(task, n, &source, rounds, &work)?;
            eprintln!(
                "{} #{n}: {} in {} rounds, checks {}",
                task.id,
                if r.accepted {
                    "accepted"
                } else {
                    "not accepted"
                },
                r.rounds,
                if r.passed { "passed" } else { "failed" }
            );
            results.runs.push(r);
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    std::fs::write(&out, serde_json::to_string_pretty(&results)? + "\n")?;
    Ok(())
}

fn run_task(task: &Task, n: u32, source: &str, rounds: u32, work: &Path) -> Result<Run> {
    let transcript = work.join("transcript.json");
    let mut cmd = Command::new(qed());
    cmd.args([
        "change",
        &task.model,
        "--request-file",
        &task.request,
        "--dry-run",
    ])
    .arg("--transcript")
    .arg(&transcript);
    if source == "replay" {
        let dir = task
            .replay
            .as_ref()
            .ok_or(format!("{}: no replay directory", task.id))?;
        let mut patches: Vec<PathBuf> = std::fs::read_dir(dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "tpatch"))
            .collect();
        patches.sort_by_key(|p| {
            p.file_stem()
                .and_then(|s| s.to_str()?.strip_prefix("round-")?.parse::<u32>().ok())
                .unwrap_or(0)
        });
        cmd.arg("--patches").args(&patches);
        cmd.args(["--rounds", &patches.len().to_string()]);
    } else if let Some(c) = source.strip_prefix("command:") {
        cmd.args(["--command", c, "--rounds", &rounds.to_string()]);
    } else {
        return Err(format!("unknown source {source:?}: use replay or command:CMD").into());
    }
    let output = cmd.output()?;
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&transcript)?)?;
    let empty = Vec::new();
    let all = t["rounds"].as_array().unwrap_or(&empty);
    let count = |o: &str| all.iter().filter(|r| r["outcome"] == o).count() as u32;
    let usage = |k: &str, camel: &str| -> u64 {
        all.iter()
            .map(|r| {
                r["usage"][k]
                    .as_u64()
                    .or(r["usage"][camel].as_u64())
                    .unwrap_or(0)
            })
            .sum()
    };
    let accepted = t["accepted"].as_bool().unwrap_or(false);
    let last_patch = all.last().and_then(|r| r["patch"].as_str()).unwrap_or("");
    let mut run = Run {
        task: task.id.clone(),
        run: n,
        accepted,
        rounds: all.len() as u32,
        invalid_rounds: count("invalid"),
        rejected_rounds: count("rejected"),
        rules_broken: all
            .iter()
            .map(|r| r["rules"].as_array().map_or(0, Vec::len) as u32)
            .sum(),
        input_tokens: usage("input_tokens", "inputTokens"),
        output_tokens: usage("output_tokens", "outputTokens"),
        cache_read_tokens: usage("cache_read_input_tokens", "cacheReadInputTokens"),
        patch_lines: if accepted {
            last_patch.lines().count() as u32
        } else {
            0
        },
        diff_lines: 0,
        passed: false,
        deterministic: true,
        failures: Vec::new(),
    };
    if accepted != task.expect_accepted {
        run.failures.push(format!(
            "the change was {}accepted",
            if accepted { "" } else { "not " }
        ));
    }
    if accepted {
        let result = String::from_utf8(output.stdout)?;
        let before = std::fs::read_to_string(&task.model)?;
        run.diff_lines = diff_lines(&before, &result);
        let file = work.join(format!("{}.tuml", task.id));
        std::fs::write(&file, &result)?;
        check(task, &result, &file, work, &mut run)?;
    }
    run.passed = run.failures.is_empty();
    Ok(run)
}

/// The hidden acceptance checks of a task, on an accepted result.
fn check(task: &Task, result: &str, file: &Path, work: &Path, run: &mut Run) -> Result<()> {
    let model = match qed_model::tuml::parse(result) {
        Ok(m) => m,
        Err(e) => {
            run.failures.push(format!("the result does not parse: {e}"));
            return Ok(());
        }
    };
    let ir = serde_json::to_value(&model)?;
    let mut ids = Vec::new();
    let mut events = Vec::new();
    collect(&ir, &mut ids, &mut events);
    for e in &task.expect_elements {
        if !ids.contains(e) {
            run.failures.push(format!("no element {e}"));
        }
    }
    for e in &task.expect_events {
        if !events.contains(e) {
            run.failures.push(format!("no event {e}"));
        }
    }
    for profile in &task.generate {
        let mut outputs = Vec::new();
        for k in 0..2 {
            let out = work.join(format!("gen-{profile}-{k}"));
            let _ = std::fs::remove_dir_all(&out);
            let status = Command::new(qed())
                .args(["gen", profile, "--model"])
                .arg(file)
                .arg("--out")
                .arg(&out)
                .output()?;
            if !status.status.success() {
                run.failures.push(format!(
                    "{profile} does not generate: {}",
                    String::from_utf8_lossy(&status.stderr).trim()
                ));
                break;
            }
            outputs.push(read_tree(&out)?);
        }
        if outputs.len() == 2 && outputs[0] != outputs[1] {
            run.deterministic = false;
            run.failures
                .push(format!("{profile} generates different files each time"));
        }
    }
    Ok(())
}

fn collect(v: &Value, ids: &mut Vec<String>, events: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(id)) = m.get("id") {
                ids.push(id.clone());
            }
            if let Some(Value::Object(e)) = m.get("event")
                && let Some(Value::String(n)) = e.get("name")
            {
                events.push(n.clone());
            }
            m.values().for_each(|x| collect(x, ids, events));
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, ids, events)),
        _ => {}
    }
}

fn read_tree(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.strip_prefix(dir)?.to_path_buf(), std::fs::read(&p)?);
            }
        }
    }
    Ok(out)
}

/// Lines added plus lines removed (longest common subsequence).
fn diff_lines(a: &str, b: &str) -> u32 {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let mut row = vec![0u32; b.len() + 1];
    for x in &a {
        let mut prev = 0;
        for (j, y) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = if x == y {
                prev + 1
            } else {
                row[j + 1].max(row[j])
            };
            prev = cur;
        }
    }
    (a.len() + b.len()) as u32 - 2 * row[b.len()]
}

/// The Wilson score interval (95%) of a proportion.
fn wilson(k: u32, n: u32) -> (f64, f64) {
    if n == 0 {
        return (0.0, 0.0);
    }
    let (k, n, z) = (f64::from(k), f64::from(n), 1.96f64);
    let p = k / n;
    let d = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / d;
    let h = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
    ((c - h).max(0.0), (c + h).min(1.0))
}

fn report(files: &[&str]) -> Result<()> {
    println!(
        "| Suite | Source | Runs | Passed (95% CI) | Accepted | Mean rounds (accepted) | Invalid rounds | Gate rejections | Tokens in / out | Mean diff lines | Deterministic |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for f in files {
        let r: Results = serde_json::from_str(&std::fs::read_to_string(f)?)?;
        let n = r.runs.len() as u32;
        let passed = r.runs.iter().filter(|x| x.passed).count() as u32;
        let accepted: Vec<&Run> = r.runs.iter().filter(|x| x.accepted).collect();
        let all_rounds: u32 = r.runs.iter().map(|x| x.rounds).sum();
        let (lo, hi) = wilson(passed, n);
        let mean = |xs: &[f64]| {
            if xs.is_empty() {
                0.0
            } else {
                xs.iter().sum::<f64>() / xs.len() as f64
            }
        };
        let pct = |k: u32, n: u32| {
            if n == 0 {
                0.0
            } else {
                100.0 * f64::from(k) / f64::from(n)
            }
        };
        println!(
            "| {} | {} | {n} | {}/{n} ({:.0}–{:.0}%) | {}/{n} | {:.2} | {:.0}% | {:.0}% | {} / {} | {:.1} | {}/{n} |",
            r.suite,
            r.source,
            passed,
            100.0 * lo,
            100.0 * hi,
            accepted.len(),
            mean(
                &accepted
                    .iter()
                    .map(|x| f64::from(x.rounds))
                    .collect::<Vec<_>>()
            ),
            pct(r.runs.iter().map(|x| x.invalid_rounds).sum(), all_rounds),
            pct(r.runs.iter().map(|x| x.rejected_rounds).sum(), all_rounds),
            r.runs.iter().map(|x| x.input_tokens).sum::<u64>(),
            r.runs.iter().map(|x| x.output_tokens).sum::<u64>(),
            mean(
                &accepted
                    .iter()
                    .map(|x| f64::from(x.diff_lines))
                    .collect::<Vec<_>>()
            ),
            r.runs.iter().filter(|x| x.deterministic).count(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_and_interval() {
        assert_eq!(diff_lines("a\nb\nc\n", "a\nc\nd\n"), 2);
        assert_eq!(diff_lines("a\n", "a\n"), 0);
        let (lo, hi) = wilson(3, 3);
        assert!(
            lo > 0.43 && lo < 0.44 && (hi - 1.0).abs() < 1e-9,
            "{lo} {hi}"
        );
    }
}
