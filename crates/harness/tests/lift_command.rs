//! `qed lift DIR`: the structure level of a small codebase of several languages, in each of
//! the forms the command has (the graph, an outline, the problems, models, a ranking, the
//! impact of a change), and its usage when it is asked wrongly.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A codebase of three files in three languages, in a folder of its own.
fn codebase(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-lift-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pkg")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    write(
        "pkg/__init__.py",
        "from .core import Engine\n\n__all__ = [\"Engine\"]\n",
    );
    write(
        "pkg/core.py",
        "\"\"\"The engine.\"\"\"\n\n\nclass Engine:\n    \"\"\"Runs things.\"\"\"\n\n    def run(self):\n        return helper()\n\n\ndef helper():\n    return 1\n",
    );
    write(
        "pkg/test_core.py",
        "from pkg.core import Engine\n\n\ndef test_run():\n    assert Engine().run() == 1\n",
    );
    write(
        "shop.rs",
        "pub struct Shop;\n\nimpl Shop {\n    pub fn open(&self) {\n        helper();\n    }\n}\n\nfn helper() {}\n",
    );
    write(
        "shop.c",
        "static int helper(int n) { return n; }\n\nint total(int n) {\n    return helper(n);\n}\n",
    );
    dir
}

fn qed(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("lift")
        .arg(dir)
        .args(args)
        .output()
        .unwrap()
}

fn said(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn the_graph_names_the_concepts_of_every_language() {
    let dir = codebase("graph");
    let json = said(&qed(&dir, &[]));
    for id in [
        "pkg.core.Engine",
        "pkg.core.helper",
        "crate.shop.Shop",
        "shop.total",
    ] {
        assert!(json.contains(id), "{id} in {json}");
    }
    // The same codebase gives the same bytes.
    assert_eq!(json, said(&qed(&dir, &[])));
}

#[test]
fn an_outline_lists_what_a_file_holds() {
    let dir = codebase("outline");
    let text = said(&qed(&dir, &["--outline", "pkg/core.py"]));
    assert!(text.contains("Engine") && text.contains("helper"), "{text}");
}

#[test]
fn the_problems_are_told_as_warnings_or_as_json() {
    let dir = codebase("check");
    let text = said(&qed(&dir, &["--check"]));
    assert_eq!(text, said(&qed(&dir, &["--check", "--format", "text"])));
    let json = said(&qed(&dir, &["--check", "--format", "json"]));
    let items: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(items.is_array(), "{json}");
    assert_eq!(json, said(&qed(&dir, &["--check", "--json"])));
}

#[test]
fn the_models_are_written_to_a_folder() {
    let dir = codebase("models");
    let out = dir.join("out");
    let result = qed(&dir, &["--tuml", out.to_str().unwrap()]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("models written"));
    let written: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(written.iter().any(|f| f.ends_with(".tuml")), "{written:?}");
}

#[test]
fn files_are_ranked_by_the_words_that_are_asked() {
    let dir = codebase("rank");
    let words = dir.join("words.txt");
    std::fs::write(&words, "the engine runs things\n").unwrap();
    let text = said(&qed(
        &dir,
        &["--rank", words.to_str().unwrap(), "--top", "2"],
    ));
    assert!(text.lines().count() <= 2, "{text}");
    assert!(text.contains("core.py"), "{text}");
}

#[test]
fn the_impact_of_a_change_reaches_the_tests() {
    let dir = codebase("impact");
    // Line 11 of pkg/core.py is `def helper():`.
    let text = said(&qed(&dir, &["--impact", "pkg/core.py:11"]));
    assert!(text.contains("changed  pkg.core.helper"), "{text}");
    assert!(text.contains("test"), "{text}");
    let near = said(&qed(&dir, &["--impact", "pkg/core.py:11", "--depth", "1"]));
    assert!(near.contains("changed  pkg.core.helper"), "{near}");
    assert!(near.lines().count() <= text.lines().count());
}

#[test]
fn a_line_with_no_concept_and_a_wrong_form_are_refused() {
    let dir = codebase("wrong");
    let none = qed(&dir, &["--impact", "pkg/core.py:900"]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("no concept at"));
    let form = qed(&dir, &["--impact", "pkg/core.py"]);
    assert!(!form.status.success());
    assert!(String::from_utf8_lossy(&form.stderr).contains("FILE:LINE"));
    let usage = qed(&dir, &["--nothing"]);
    assert!(!usage.status.success());
    assert!(String::from_utf8_lossy(&usage.stderr).contains("usage: qed lift DIR"));
    let rank = qed(&dir, &["--rank", "words.txt", "--bogus"]);
    assert!(!rank.status.success());
}
