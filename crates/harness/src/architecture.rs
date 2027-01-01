//! `qed architecture` (steps 56g and 56h): qed's own parts as a model,
//! `model/self/architecture.tuml`, checked against the repository and
//! measured. Each crate, directory or file of qed is a part with how it is
//! made (generated, written in qed's languages, a port with a model
//! contract, the trusted base, or hand-written); a file belongs to the part
//! with the longest path that contains it. The measure counts the lines of
//! each kind, tests apart, so that self-hosting is seen to progress.

mod origins;

use qed_model::instances::{Datum, Instance};
use qed_model::ir::Model;
use std::collections::BTreeMap;
use std::path::Path;

const MODEL: &str = "model/self/architecture.tuml";

/// The measure CI keeps: the trusted base may not grow, nor the share made fall.
const BASELINE: &str = "model/self/architecture.measure";

/// What is qed's own: the roots every source file of which must belong to a
/// part. Domain models, fixtures, sessions and review pages are not qed.
const ROOTS: [&str; 11] = [
    "bindings/node/native/src",
    "bindings/python/src",
    "crates",
    "lean",
    "generated/self",
    "model/self",
    "model/transformations",
    "model/grammar",
    "model/targets",
    "model/units",
    "model/lexicon",
];

/// The kinds of files counted: code, models and grammars.
const EXTENSIONS: [&str; 4] = ["rs", "lean", "tuml", "ebnf"];

/// How parts are made, in the order of the model.
pub const MAKINGS: [&str; 5] = ["Generated", "Model", "Port", "Trusted", "Handwritten"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub path: String,
    pub making: String,
    pub models: Vec<String>,
    pub uses: Vec<String>,
    pub next: Option<String>,
}

fn texts(d: &Datum) -> Vec<String> {
    match d {
        Datum::TextDatum { value } => vec![value.clone()],
        Datum::ListDatum { items } => items.iter().flat_map(texts).collect(),
        _ => Vec::new(),
    }
}

/// The value an instance gives to an attribute of its class.
fn slot<'i>(i: &'i Instance, feature: &str) -> Option<&'i Datum> {
    let name = format!("{}.{feature}", i.class);
    i.slots.iter().find(|s| s.feature == name).map(|s| &s.value)
}

/// The same as one text: a text, or the name of a literal.
fn text_of(i: &Instance, feature: &str) -> Option<String> {
    match slot(i, feature)? {
        Datum::LiteralDatum { literal } => literal.rsplit('.').next().map(str::to_string),
        d => texts(d).into_iter().next(),
    }
}

fn read(text: &str) -> Result<Model, String> {
    qed_model::tuml::parse(text).map_err(|e| format!("{MODEL}: {e}"))
}

/// The parts of an architecture model.
pub fn parts(model: &Model) -> Result<Vec<Part>, String> {
    let mut out = Vec::new();
    for i in model.instances.iter().filter(|i| i.class == "Part") {
        let need = |f: &str| {
            text_of(i, f).ok_or_else(|| format!("{MODEL}: the part {} has no {f}", i.name))
        };
        out.push(Part {
            name: i.name.clone(),
            path: need("path")?,
            making: need("making")?,
            models: slot(i, "models").map(texts).unwrap_or_default(),
            uses: slot(i, "uses").map(texts).unwrap_or_default(),
            next: text_of(i, "next"),
        });
    }
    Ok(out)
}

/// The part a file belongs to: the one with the longest path containing it.
pub fn owner<'p>(parts: &'p [Part], file: &str) -> Option<&'p Part> {
    parts
        .iter()
        .filter(|p| {
            file == p.path
                || file
                    .strip_prefix(&p.path)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|p| p.path.len())
}

/// Whether a file is a test, counted apart: under a `tests` directory, or
/// what the tests keep of hand-written code a generated part replaced, their
/// oracle (`by_hand`, compiled for tests only).
fn is_test(file: &str) -> bool {
    file.split('/')
        .any(|c| c == "tests" || c == "by_hand" || c == "by_hand.rs")
}

/// The source files of qed, relative to `root`, sorted.
fn files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if p.is_dir() {
                if !matches!(name, ".lake" | "target" | "node_modules") {
                    walk(root, &p, out);
                }
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e))
                // Lake's build file is configuration.
                && name != "lakefile.lean"
            {
                let rel = p.strip_prefix(root).unwrap_or(&p);
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    for r in ROOTS {
        walk(root, &root.join(r), &mut out);
    }
    out
}

fn lines(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .map(|t| t.lines().count())
        .unwrap_or(0)
}

/// The crates of the workspace, each with the paths of the crates it
/// depends on (its `[dependencies]`, not its development ones).
fn workspace(root: &Path) -> Result<BTreeMap<String, Vec<String>>, String> {
    let read = |p: &Path| -> Result<toml::Value, String> {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        toml::from_str::<toml::Value>(&text).map_err(|e| format!("{}: {e}", p.display()))
    };
    let top = read(&root.join("Cargo.toml"))?;
    let ws = &top["workspace"];
    let keys: BTreeMap<&str, &str> = ws
        .get("dependencies")
        .and_then(|d| d.as_table())
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.as_str(), v.get("path")?.as_str()?)))
        .collect();
    let mut out = BTreeMap::new();
    for m in ws
        .get("members")
        .and_then(|m| m.as_array())
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str())
    {
        let manifest = read(&root.join(m).join("Cargo.toml"))?;
        let mut uses: Vec<String> = manifest
            .get("dependencies")
            .and_then(|d| d.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(k, _)| keys.get(k.as_str()).map(|p| p.to_string()))
            .collect();
        uses.sort();
        out.insert(m.to_string(), uses);
    }
    Ok(out)
}

/// What differs between the model and the repository at `root`.
pub fn problems(parts: &[Part], root: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if parts[..i].iter().any(|q| q.path == p.path) {
            out.push(format!("{}: the path {} is another part's", p.name, p.path));
        }
        if !root.join(&p.path).exists() {
            out.push(format!("{}: {} does not exist", p.name, p.path));
        }
        for m in &p.models {
            if !root.join(m).exists() {
                out.push(format!("{}: its model {m} does not exist", p.name));
            }
        }
    }
    let crates = workspace(root)?;
    for (path, deps) in &crates {
        match parts.iter().find(|p| &p.path == path) {
            None => out.push(format!(
                "the crate {path} is not a part: add it to {MODEL} with how it is made"
            )),
            Some(p) => {
                let mut uses = p.uses.clone();
                uses.sort();
                if &uses != deps {
                    out.push(format!(
                        "{}: uses {} in the model, but {path}/Cargo.toml depends on {}",
                        p.name,
                        list(&uses),
                        list(deps)
                    ));
                }
            }
        }
    }
    for p in parts.iter().filter(|p| !p.uses.is_empty()) {
        if !crates.contains_key(&p.path) {
            out.push(format!(
                "{}: only a crate of the workspace uses crates",
                p.name
            ));
        }
    }
    for f in files(root) {
        if owner(parts, &f).is_none() {
            out.push(format!("{f} belongs to no part of {MODEL}"));
        }
    }
    Ok(out)
}

fn list(xs: &[String]) -> String {
    if xs.is_empty() {
        "no crate".into()
    } else {
        xs.join(", ")
    }
}

/// Lines of each part, apart from tests: (part index, lines, test lines).
pub fn measure(parts: &[Part], root: &Path) -> Vec<(usize, usize, usize)> {
    let mut count = vec![(0, 0); parts.len()];
    for f in files(root) {
        if let Some(p) = owner(parts, &f) {
            let i = parts.iter().position(|q| q == p).expect("a part");
            let n = lines(&root.join(&f));
            if is_test(&f) {
                count[i].1 += n;
            } else {
                count[i].0 += n;
            }
        }
    }
    count
        .into_iter()
        .enumerate()
        .map(|(i, (n, t))| (i, n, t))
        .collect()
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The measure as text or Markdown: lines per making, then per part.
pub fn report(parts: &[Part], counts: &[(usize, usize, usize)], markdown: bool) -> String {
    let mut by: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (i, n, t) in counts {
        let e = by.entry(parts[*i].making.as_str()).or_default();
        e.0 += n;
        e.1 += t;
    }
    let total: usize = by.values().map(|v| v.0).sum();
    let percent = |n: usize| (n * 100 + total / 2).checked_div(total).unwrap_or(0);
    let mut out = String::new();
    if markdown {
        out += "## Self-hosting of qed\n\nLines of qed's own code, models and grammars by how they are made (`model/self/architecture.tuml`; tests apart).\n\n| Making | Lines | Share | Tests |\n| --- | ---: | ---: | ---: |\n";
    } else {
        out += "self-hosting of qed (model/self/architecture.tuml), lines without tests:\n";
    }
    for m in MAKINGS {
        let (n, t) = by.get(m).copied().unwrap_or_default();
        if markdown {
            out += &format!(
                "| {m} | {} | {}% | {} |\n",
                thousands(n),
                percent(n),
                thousands(t)
            );
        } else {
            out += &format!(
                "  {m:<12} {:>8}  {:>3}%   tests {:>7}\n",
                thousands(n),
                percent(n),
                thousands(t)
            );
        }
    }
    let made = by.get("Generated").map_or(0, |v| v.0) + by.get("Model").map_or(0, |v| v.0);
    let summary = format!(
        "generated or written in qed: {}%; ports: {}%; trusted base: {}%; hand-written: {}%",
        percent(made),
        percent(by.get("Port").map_or(0, |v| v.0)),
        percent(by.get("Trusted").map_or(0, |v| v.0)),
        percent(by.get("Handwritten").map_or(0, |v| v.0)),
    );
    if markdown {
        out += &format!(
            "\n{summary}.\n\n| Part | Path | Making | Lines | Next |\n| --- | --- | --- | ---: | --- |\n"
        );
    } else {
        out += &format!("{summary}\n\nparts:\n");
    }
    let mut rows: Vec<_> = counts.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (i, n, _) in rows {
        let p = &parts[*i];
        let next = p.next.as_deref().unwrap_or("");
        if markdown {
            out += &format!(
                "| {} | `{}` | {} | {} | {next} |\n",
                p.name,
                p.path,
                p.making,
                thousands(*n)
            );
        } else {
            out += &format!(
                "  {:<11} {:>8}  {:<34} {next}\n",
                p.making,
                thousands(*n),
                p.path
            );
        }
    }
    out
}

/// The lines (without tests) and the test lines of each making.
fn by_making(parts: &[Part], counts: &[(usize, usize, usize)]) -> BTreeMap<String, (usize, usize)> {
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, n, t) in counts {
        let e = by.entry(parts[*i].making.clone()).or_default();
        e.0 += n;
        e.1 += t;
    }
    by
}

/// The share, in tenths of a percent, of what is generated or written in qed.
fn made_share(by: &BTreeMap<String, (usize, usize)>) -> usize {
    let total: usize = by.values().map(|v| v.0).sum();
    let made = by.get("Generated").map_or(0, |v| v.0) + by.get("Model").map_or(0, |v| v.0);
    (made * 1000 + total / 2).checked_div(total).unwrap_or(0)
}

/// How far the generated or written-in-qed share may fall below the baseline
/// (tenths of a percent) before the check fails.
const SHARE_SLACK: usize = 10;

/// The baseline as written: a making, its lines, its test lines.
pub fn baseline_text(by: &BTreeMap<String, (usize, usize)>) -> String {
    let mut out = String::from(
        "# The self-hosting measure that CI keeps (qed architecture --baseline).\n\
         # A making, its lines, its test lines. Written by `qed architecture --bless`.\n\
         # The trusted base may not grow, and what is generated or written in qed may not\n\
         # fall by more than a point of the whole, until this file is written again.\n",
    );
    for m in MAKINGS {
        let (n, t) = by.get(m).copied().unwrap_or_default();
        out += &format!("{m}\t{n}\t{t}\n");
    }
    out
}

fn read_baseline(text: &str) -> Result<BTreeMap<String, (usize, usize)>, String> {
    let mut by = BTreeMap::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        let [m, n, t] = f[..] else {
            return Err(format!(
                "the baseline line `{line}` is not a making and two numbers"
            ));
        };
        let n = n.parse().map_err(|_| format!("`{n}` is not a number"))?;
        let t = t.parse().map_err(|_| format!("`{t}` is not a number"))?;
        by.insert(m.to_string(), (n, t));
    }
    Ok(by)
}

/// What changed since the baseline, as text, and what the baseline refuses.
pub fn against_baseline(
    now: &BTreeMap<String, (usize, usize)>,
    then: &BTreeMap<String, (usize, usize)>,
    markdown: bool,
) -> (String, Vec<String>) {
    let signed = |a: usize, b: usize| format!("{:+}", a as i64 - b as i64);
    let mut out = String::new();
    if markdown {
        out += "\nSince the baseline (`model/self/architecture.measure`):\n\n| Making | Lines | Tests |\n| --- | ---: | ---: |\n";
    } else {
        out += "\nsince the baseline:\n";
    }
    for m in MAKINGS {
        let a = now.get(m).copied().unwrap_or_default();
        let b = then.get(m).copied().unwrap_or_default();
        if markdown {
            out += &format!("| {m} | {} | {} |\n", signed(a.0, b.0), signed(a.1, b.1));
        } else {
            out += &format!(
                "  {m:<12} {:>8}  tests {:>7}\n",
                signed(a.0, b.0),
                signed(a.1, b.1)
            );
        }
    }
    let mut problems = Vec::new();
    let (trusted, was) = (
        now.get("Trusted").map_or(0, |v| v.0),
        then.get("Trusted").map_or(0, |v| v.0),
    );
    if trusted > was {
        problems.push(format!(
            "the trusted base grew from {was} to {trusted} lines: write the baseline again (qed architecture --bless) only if it has to"
        ));
    }
    let (share, before) = (made_share(now), made_share(then));
    if share + SHARE_SLACK < before {
        problems.push(format!(
            "what is generated or written in qed fell from {}.{}% to {}.{}% of the whole: more than a point",
            before / 10,
            before % 10,
            share / 10,
            share % 10
        ));
    }
    (out, problems)
}

/// `qed architecture [--check] [--baseline|--bless] [--format text|markdown]`.
pub fn run(args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let mut check = false;
    let mut markdown = false;
    let (mut baseline, mut bless) = (false, false);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match *a {
            "--check" => check = true,
            "--baseline" => baseline = true,
            "--bless" => bless = true,
            "--format" => match rest.next() {
                Some(&"markdown") => markdown = true,
                Some(&"text") => markdown = false,
                _ => return Err("--format takes text or markdown".into()),
            },
            other => return Err(format!("unknown argument {other}").into()),
        }
    }
    let root = Path::new(".");
    let text = std::fs::read_to_string(MODEL).map_err(|e| format!("{MODEL}: {e}"))?;
    let model = read(&text)?;
    let (parts, groups) = (parts(&model)?, origins::groups(&model)?);
    let (cases, astray) = origins::measure(&groups, root);
    if check {
        let mut problems = problems(&parts, root)?;
        problems.extend(astray);
        if !problems.is_empty() {
            for p in &problems {
                eprintln!("error: {p}");
            }
            return Err(format!(
                "{} difference(s) between {MODEL} and the repository",
                problems.len()
            )
            .into());
        }
        eprintln!("qed: the repository is as {MODEL} says");
    }
    let counts = measure(&parts, root);
    print!("{}", report(&parts, &counts, markdown));
    print!("{}", origins::report(&groups, &cases, markdown));
    let now = by_making(&parts, &counts);
    if bless {
        std::fs::write(BASELINE, baseline_text(&now)).map_err(|e| format!("{BASELINE}: {e}"))?;
        eprintln!("qed: {BASELINE} written");
    }
    if baseline {
        let then = read_baseline(
            &std::fs::read_to_string(BASELINE).map_err(|e| format!("{BASELINE}: {e}"))?,
        )?;
        let (text, problems) = against_baseline(&now, &then, markdown);
        print!("{text}");
        if !problems.is_empty() {
            for p in &problems {
                eprintln!("error: {p}");
            }
            return Err(format!("{} difference(s) from {BASELINE}", problems.len()).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    fn model() -> Vec<Part> {
        parts(&read(&std::fs::read_to_string(root().join(MODEL)).unwrap()).unwrap()).unwrap()
    }

    #[test]
    fn the_repository_is_as_the_architecture_says() {
        let problems = problems(&model(), root()).unwrap();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_baseline_refuses_a_bigger_trusted_base_and_a_fall_of_what_is_made() {
        let by = |g: usize, tr: usize, h: usize| {
            let mut m = BTreeMap::new();
            m.insert("Generated".to_string(), (g, 0));
            m.insert("Trusted".to_string(), (tr, 0));
            m.insert("Handwritten".to_string(), (h, 0));
            m
        };
        let then = by(1000, 100, 1000);
        assert!(
            against_baseline(&by(1000, 100, 1000), &then, false)
                .1
                .is_empty()
        );
        // A trusted base that is one line longer.
        assert_eq!(
            against_baseline(&by(1000, 101, 1000), &then, false).1.len(),
            1
        );
        // More that is made is fine; a share that falls by less than a point is too.
        assert!(
            against_baseline(&by(2000, 100, 1000), &then, false)
                .1
                .is_empty()
        );
        assert!(
            against_baseline(&by(1000, 100, 1020), &then, false)
                .1
                .is_empty()
        );
        // A hand-written part that doubles takes the share down by more than a point.
        assert_eq!(
            against_baseline(&by(1000, 100, 2000), &then, false).1.len(),
            1
        );
        // What is written is read back.
        let text = baseline_text(&then);
        assert_eq!(
            read_baseline(&text).unwrap().get("Trusted"),
            Some(&(100, 0))
        );
    }

    #[test]
    fn a_file_belongs_to_the_longest_path() {
        let parts = model();
        assert_eq!(
            owner(&parts, "crates/mda/src/oracle.rs").unwrap().making,
            "Port"
        );
        assert_eq!(
            owner(&parts, "crates/mda/src/lib.rs").unwrap().making,
            "Handwritten"
        );
        assert_eq!(
            owner(&parts, "generated/self/rust/ir.rs").unwrap().making,
            "Generated"
        );
        assert!(owner(&parts, "crates/mdax/src/lib.rs").is_none());
    }

    #[test]
    fn every_making_is_measured() {
        let parts = model();
        let text = report(&parts, &measure(&parts, root()), false);
        for m in MAKINGS {
            assert!(text.contains(m), "{m}");
        }
    }
}
