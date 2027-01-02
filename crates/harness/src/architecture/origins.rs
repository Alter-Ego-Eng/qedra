//! Where qed's own tests come from (step 65g): the groups of tests of
//! `model/self/architecture.tuml`, each with its origin and its reason,
//! checked against the repository and counted. A case is what its runner
//! calls one: a `#[test]` of Rust, a `test(…)` of TypeScript, a `def test_`
//! of Python, an `example` or a `#guard` of Lean, a recorded session, an
//! example of an operation in a model of qed (step 65k).

use super::{MODEL, slot, text_of, texts, thousands};
use qed_model::ir::Model;
use std::path::Path;

/// Where the tests of qed are.
const ROOTS: [&str; 7] = [
    "bindings",
    "components",
    "crates",
    "generated/self",
    "lean",
    "model/self",
    "model/sessions",
];

/// Where tests come from, in the order of the model, with what is said of it.
const ORIGINS: [(&str, &str); 3] = [
    ("Derived", "generated from a model"),
    ("Said", "said in a model"),
    ("Coded", "written by hand"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub paths: Vec<String>,
    pub origin: String,
    pub reason: String,
    pub next: Option<String>,
}

/// The groups of tests of an architecture model.
pub fn groups(model: &Model) -> Result<Vec<Group>, String> {
    let mut out = Vec::new();
    for i in model.instances.iter().filter(|i| i.class == "TestGroup") {
        let need = |f: &str| {
            text_of(i, f).ok_or_else(|| format!("{MODEL}: the group {} has no {f}", i.name))
        };
        out.push(Group {
            name: i.name.clone(),
            paths: slot(i, "paths").map(texts).unwrap_or_default(),
            origin: need("origin")?,
            reason: need("reason")?,
            next: text_of(i, "next"),
        });
    }
    Ok(out)
}

/// The group a file belongs to: the one with the longest path containing it.
fn owner(groups: &[Group], file: &str) -> Option<usize> {
    let within = |p: &String| {
        let rest = file.strip_prefix(p.as_str())?;
        (rest.is_empty() || rest.starts_with('/')).then_some(p.len())
    };
    groups
        .iter()
        .enumerate()
        .filter_map(|(i, g)| Some((g.paths.iter().filter_map(within).max()?, i)))
        .max()
        .map(|(_, i)| i)
}

/// The cases of a file, by its path from the root and its text.
pub fn cases(path: &str, text: &str) -> usize {
    let name = path.rsplit('/').next().unwrap_or(path);
    let count = |starts: &[&str]| {
        text.lines()
            .filter(|l| starts.iter().any(|s| l.trim_start().starts_with(s)))
            .count()
    };
    match name.rsplit_once('.').map(|(_, e)| e) {
        Some("rs") => {
            let all_tests = super::is_test(path) || name.ends_with("tests.rs");
            // Elsewhere a `#[test]` before the tests of the file is one that
            // a generator writes, in the text of its template.
            text.lines()
                .skip_while(|l| {
                    let l = l.trim_start();
                    !(all_tests || l.starts_with("#[cfg(") && l.contains("test"))
                })
                .filter(|l| matches!(l.trim(), "#[test]" | "#[tokio::test]"))
                .count()
        }
        Some("py") if name.starts_with("test_") => count(&["def test_", "async def test_"]),
        Some("ts") if name.ends_with(".test.ts") => count(&["test("]),
        Some("lean") => count(&["example ", "#guard "]),
        Some("tuml") => {
            // The lines of each `Examples of …:`, up to the next declaration.
            let mut inside = false;
            text.lines()
                .filter(|l| {
                    if !l.is_empty() && !l.starts_with([' ', '>']) {
                        inside = l.starts_with("Examples of ");
                    }
                    inside && l.starts_with("  - ")
                })
                .count()
        }
        Some("txt") if path.starts_with("model/sessions/") && name == "request.txt" => 1,
        _ => 0,
    }
}

/// The files of `root` that hold tests, with their cases, sorted.
fn files(root: &Path) -> Vec<(String, usize)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, usize)>) {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        for p in entries.map(|e| e.path()) {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if p.is_dir() {
                if !matches!(name, "target" | "node_modules") && !name.starts_with('.') {
                    walk(root, &p, out);
                }
                continue;
            }
            let known = [".rs", ".py", ".ts", ".lean", ".tuml"]
                .iter()
                .any(|e| name.ends_with(e));
            if !known && name != "request.txt" {
                continue;
            }
            let path = p.strip_prefix(root).unwrap_or(&p).to_string_lossy();
            let path = path.replace('\\', "/");
            let n = std::fs::read_to_string(&p).map_or(0, |t| cases(&path, &t));
            if n > 0 {
                out.push((path, n));
            }
        }
    }
    let mut out = Vec::new();
    for r in ROOTS {
        walk(root, &root.join(r), &mut out);
    }
    out.sort();
    out
}

/// The cases of each group, and what differs between the model and the
/// repository: a test of no group, a path that is missing, a group of none.
pub fn measure(groups: &[Group], root: &Path) -> (Vec<usize>, Vec<String>) {
    let mut counts = vec![0; groups.len()];
    let mut problems = Vec::new();
    for (path, n) in files(root) {
        match owner(groups, &path) {
            Some(i) => counts[i] += n,
            None => problems.push(format!(
                "the tests of {path} belong to no group of {MODEL}: add it with where they come from and why"
            )),
        }
    }
    for (g, n) in groups.iter().zip(&counts) {
        for p in g.paths.iter().filter(|p| !root.join(p).exists()) {
            problems.push(format!("{}: {p} does not exist", g.name));
        }
        if *n == 0 {
            problems.push(format!("{}: the group has no tests", g.name));
        }
    }
    (counts, problems)
}

/// The measure as text or Markdown: cases per origin, then per group.
pub fn report(groups: &[Group], counts: &[usize], markdown: bool) -> String {
    let total: usize = counts.iter().sum();
    let mut out = match markdown {
        true => "\n## Tests of qed\n\nCases by where they come from (the groups of tests of `model/self/architecture.tuml`).\n\n| Origin | Cases | Share |\n| --- | ---: | ---: |\n".to_string(),
        false => "\ntests of qed, cases by where they come from:\n".to_string(),
    };
    for (origin, said) in ORIGINS {
        let n: usize = groups
            .iter()
            .zip(counts)
            .filter(|(g, _)| g.origin == origin)
            .map(|(_, n)| n)
            .sum();
        let share = (n * 100 + total / 2).checked_div(total).unwrap_or(0);
        out += &match markdown {
            true => format!("| {said} | {} | {share}% |\n", thousands(n)),
            false => format!("  {said:<24} {:>6}  {share:>3}%\n", thousands(n)),
        };
    }
    out += match markdown {
        true => "\n| Group | Cases | From | Why | Next |\n| --- | ---: | --- | --- | --- |\n",
        false => "\n",
    };
    let mut rows: Vec<_> = groups.iter().zip(counts).collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then(a.0.name.cmp(&b.0.name)));
    for (g, n) in rows {
        let next = g.next.as_deref().unwrap_or("");
        out += &match markdown {
            true => format!(
                "| {} | {} | {} | {} | {next} |\n",
                g.name,
                thousands(*n),
                g.origin,
                g.reason
            ),
            false => format!(
                "  {:<16} {:>6}  {:<8} {}{}\n",
                g.name,
                thousands(*n),
                g.origin,
                g.reason,
                if next.is_empty() {
                    String::new()
                } else {
                    format!(" (next: {next})")
                }
            ),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, origin: &str, paths: &[&str]) -> Group {
        Group {
            name: name.into(),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            origin: origin.into(),
            reason: "so".into(),
            next: None,
        }
    }

    #[test]
    fn a_case_is_what_its_runner_calls_one() {
        let rust = "const T: &str = \"\n#[test]\n\";\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {}\n}\n";
        assert_eq!(
            cases("crates/a/src/lib.rs", rust),
            1,
            "a template's is none"
        );
        assert_eq!(cases("crates/a/tests/all.rs", rust), 2);
        assert_eq!(cases("crates/a/src/lib.rs", "fn a() {}\n"), 0);
        let python = "def helper(): ...\ndef test_a(): ...\n    async def test_b(self): ...\n";
        assert_eq!(cases("bindings/test_a.py", python), 2);
        assert_eq!(cases("bindings/a.py", python), 0);
        assert_eq!(cases("x/a.test.ts", "test(\"a\", f);\nlatest(1);\n"), 1);
        assert_eq!(cases("x/a.ts", "test(\"a\", f);\n"), 0);
        assert_eq!(cases("lean/A.lean", "example : 1 = 1 := rfl\n"), 1);
        assert_eq!(cases("model/sessions/a/request.txt", "Do it.\n"), 1);
        let model = "Examples of f:\n> Both.\n  - with 1 as the x, it gives 2\n    > So.\n  - with 2 as the x, it refuses\n\nA Tank has:\n  - level: integer\n";
        assert_eq!(cases("model/self/a.tuml", model), 2);
    }

    #[test]
    fn a_test_of_no_group_is_told() {
        let root = std::env::temp_dir().join(format!("qed-origins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["crates/a/tests/web", "crates/b/tests"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join("t.rs"), "#[test]\nfn t() {}\n").unwrap();
        }
        let groups = [
            group("Plain", "Coded", &["crates/a"]),
            group("Web", "Said", &["crates/a/tests/web"]),
            group("Gone", "Coded", &["crates/c"]),
        ];
        let (counts, problems) = measure(&groups, &root);
        std::fs::remove_dir_all(&root).unwrap();
        // The longest path has it, and only once.
        assert_eq!(counts, [0, 1, 0]);
        let told = problems.join("\n");
        for said in [
            "the tests of crates/b/tests/t.rs belong to no group",
            "Plain: the group has no tests",
            "Gone: crates/c does not exist",
        ] {
            assert!(told.contains(said), "{told}");
        }
        let text = report(&groups, &[3, 1, 0], false);
        assert!(
            text.contains("written by hand") && text.contains("75%"),
            "{text}"
        );
    }

    #[test]
    fn every_test_of_qed_says_where_it_comes_from() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let model = super::super::read(&std::fs::read_to_string(root.join(MODEL)).unwrap());
        let groups = groups(&model.unwrap()).unwrap();
        let (_, problems) = measure(&groups, root);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for g in &groups {
            let known = ORIGINS.iter().any(|(o, _)| *o == g.origin);
            assert!(known, "{}: {}", g.name, g.origin);
        }
    }
}
