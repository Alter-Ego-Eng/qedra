//! `qed merge` on the command line and as Git's driver (steps 61b, 61e).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 9, initially 0
  - colour: text of at most 9 characters

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

fn gate() -> Option<String> {
    let g = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lean/.lake/build/bin/qed-check"
    );
    std::path::Path::new(g).exists().then(|| g.to_string())
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-merge-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs a program there: its exit status, output and errors.
fn run(dir: &Path, gate: &str, program: &str, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("QED_CHECK", gate)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        out.status.code().unwrap_or(-1),
        text(&out.stdout),
        text(&out.stderr),
    )
}

#[test]
fn changes_wrong_only_together_are_named() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = scratch("together");
    let boost = "  - on boost, Lit becomes Lit if the level is at most 4, then set the level to the level plus 5\n";
    let ours = LAMP.replace("0 to 9,", "0 to 7,").replace(
        "  - colour",
        "  - age: integer from 0 to 5, initially 0\n  - colour",
    );
    let theirs = format!("{LAMP}{boost}").replace("at most 9 characters", "at most 20 characters");
    for (n, t) in [("b.tuml", LAMP), ("o.tuml", &ours), ("t.tuml", &theirs)] {
        std::fs::write(dir.join(n), t).unwrap();
    }
    for one in ["o.tuml", "t.tuml"] {
        assert_eq!(
            run(&dir, &gate, env!("CARGO_BIN_EXE_qed"), &["check", one]).0,
            0
        );
    }
    let args = ["merge", "b.tuml", "o.tuml", "t.tuml", "--json"];
    let (status, out, err) = run(&dir, &gate, env!("CARGO_BIN_EXE_qed"), &args);
    assert_eq!(status, 1, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["passes"], false);
    let c = &v["conflicts"][0];
    assert_eq!(c["rule"], "M.Together", "{v:#}");
    let changes: Vec<&str> = c["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(changes[0], "one changes the range of Lamp.level");
    assert!(
        changes[1].starts_with("the other adds the transition"),
        "{changes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_can_be_taken_passes_the_gate() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = scratch("take");
    let base = format!(
        "{LAMP}  - on boost, Lit becomes Lit if the level is at most 4, then set the level to the level plus 5\n"
    );
    // Theirs narrows the range, and also what the effect needs of it.
    let ours = base.replace("0 to 9,", "0 to 20,");
    let theirs = base
        .replace("0 to 9,", "0 to 7,")
        .replace("at most 4", "at most 2");
    let theirs_only = base.replace("0 to 9,", "0 to 12,");
    let write = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
    write("b.tuml", &base);
    write("o.tuml", &ours);
    write("t.tuml", &theirs);
    let qed = |more: &[&str]| {
        let args = [&["merge", "b.tuml", "o.tuml", "t.tuml"], more].concat();
        run(&dir, &gate, env!("CARGO_BIN_EXE_qed"), &args)
    };
    let (_, out, _) = qed(&["--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        v["conflicts"][0]["candidates"],
        serde_json::json!(["ours", "theirs", "wider"])
    );
    write("t.tuml", &theirs_only);
    let (status, out, err) = qed(&["--take", "Lamp.level=wider"]);
    assert_eq!(status, 0, "{err}");
    assert!(out.contains("0 to 20,"), "{out}");
    // An effect that only the range of ours allows: theirs is not offered.
    write(
        "o.tuml",
        &ours.replace("level is at most 4", "level is at most 15"),
    );
    let (_, out, _) = qed(&["--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        v["conflicts"][0]["candidates"],
        serde_json::json!(["ours", "wider"]),
        "{v:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn git_merges_models_once_asked() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = scratch("git");
    let git = |args: &[&str]| run(&dir, &gate, "git", args);
    let write = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let commit = |m: &str| {
        assert_eq!(git(&["add", "-A"]).0, 0);
        let (s, o, e) = git(&["commit", "-q", "-m", m]);
        assert_eq!(s, 0, "{o}{e}");
    };
    assert_eq!(git(&["init", "-q", "-b", "main"]).0, 0);
    let qed = env!("CARGO_BIN_EXE_qed");
    assert_eq!(run(&dir, &gate, qed, &["setup", "git", "--check"]).0, 1);
    assert!(
        !dir.join(".gitattributes").exists(),
        "--check changes nothing"
    );
    write("model/lamp.tuml", LAMP);
    write("generated/local/lamp/x.sql", "a\nb\n");
    commit("base");
    // Both add an attribute at the same place: a conflict of lines.
    let colour = "  - colour: text of at most 9 characters\n";
    let change = |new: &str| LAMP.replace(colour, &format!("{colour}  - {new}\n"));
    git(&["checkout", "-q", "-b", "ben"]);
    write(
        "model/lamp.tuml",
        &change("weight:  integer from 0 to 50, initially 0"),
    );
    write("generated/local/lamp/x.sql", "a\nweight\n");
    commit("ben");
    git(&["checkout", "-q", "main"]);
    write(
        "model/lamp.tuml",
        &change("age: integer from 0 to 5, initially 0"),
    );
    write("generated/local/lamp/x.sql", "a\nage\n");
    commit("ada");
    assert_ne!(git(&["merge", "ben"]).0, 0, "Git alone stops");
    git(&["merge", "--abort"]);

    let (s, said, e) = run(&dir, &gate, qed, &["setup", "git"]);
    assert_eq!(s, 0, "{e}");
    assert!(said.contains(".gitattributes: *.tuml merge=qed"), "{said}");
    // Not on PATH here: Git is told where this qed is.
    assert!(said.contains("qed is not on PATH"), "{said}");
    let (_, driver, _) = git(&["config", "merge.qed.driver"]);
    assert!(driver.contains(&qed.replace('\\', "/")), "{driver}");
    assert_eq!(run(&dir, &gate, qed, &["setup", "git", "--check"]).0, 0);
    commit("attributes");
    // Without qed the lines are merged, with their marks: nothing is lost
    // unseen.
    let gone = driver
        .trim()
        .replace(&qed.replace('\\', "/"), "/no/such/qed");
    git(&["config", "merge.qed.driver", &gone]);
    let (s, _, e) = git(&["merge", "-q", "-m", "both", "ben"]);
    assert!(s == 1 && e.contains("qed is not found"), "{e}");
    let lines = std::fs::read_to_string(dir.join("model/lamp.tuml")).unwrap();
    assert!(
        lines.contains("<<<<<<< ours") && lines.contains("- age: ") && lines.contains("- weight: "),
        "{lines}"
    );
    git(&["merge", "--abort"]);
    git(&["config", "merge.qed.driver", driver.trim()]);
    let (s, o, e) = git(&["merge", "-q", "-m", "both", "ben"]);
    assert_eq!(s, 0, "{o}{e}");
    assert!(
        e.contains("generated: not merged") && e.contains("qed gen local"),
        "{e}"
    );
    let merged = std::fs::read_to_string(dir.join("model/lamp.tuml")).unwrap();
    assert!(
        merged.contains("  - age: integer from 0 to 5, initially 0\n  - weight:  integer from 0 to 50, initially 0\n"),
        "{merged}"
    );

    // Two answers: Git stops, and the marks do not read.
    git(&["checkout", "-q", "-b", "cleo"]);
    write("model/lamp.tuml", &merged.replace("0 to 9,", "0 to 8,"));
    commit("cleo");
    git(&["checkout", "-q", "main"]);
    write("model/lamp.tuml", &merged.replace("0 to 9,", "0 to 20,"));
    commit("ada again");
    let (s, o, e) = git(&["merge", "cleo"]);
    assert_eq!(s, 1, "{o}{e}");
    assert!(e.contains("M.Property") && e.contains("Lamp.level"), "{e}");
    let marked = std::fs::read_to_string(dir.join("model/lamp.tuml")).unwrap();
    assert!(
        marked.contains("<<<<<<< ours") && marked.contains("0 to 8,"),
        "{marked}"
    );
    assert_ne!(run(&dir, &gate, qed, &["check", "model/lamp.tuml"]).0, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is no model is merged by lines, as Git would: with its marks where
/// both changed the same.
#[test]
fn what_is_no_model_is_merged_by_lines() {
    let dir = scratch("lines");
    let base = "Target C, version 1.\n\none\ntwo\nthree\nfour\nfive\n";
    for (name, text) in [
        ("b.tuml", base.to_string()),
        ("o.tuml", base.replace("one", "ours")),
        ("t.tuml", base.replace("five", "theirs")),
        ("c.tuml", base.replace("one", "others")),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let merge = |theirs: &str, more: &[&str]| {
        let args = [&["merge", "b.tuml", "o.tuml", theirs], more].concat();
        run(&dir, "/none", env!("CARGO_BIN_EXE_qed"), &args)
    };
    let (status, out, err) = merge("t.tuml", &[]);
    assert_eq!(status, 0, "{err}");
    assert_eq!(out, base.replace("one", "ours").replace("five", "theirs"));
    let (status, _, err) = merge("c.tuml", &["--out", "m.tuml"]);
    assert_eq!(status, 1, "{err}");
    let merged = std::fs::read_to_string(dir.join("m.tuml")).unwrap();
    assert!(
        merged.contains("<<<<<<< ours\nours\n") && merged.contains("others\n>>>>>>> theirs\n"),
        "{merged}"
    );
    // A file that is generated stays ours, and how to make it again is said.
    let path = ["--generated", "--path", "generated/local/shop/schema.sql"];
    let (status, _, err) = merge("t.tuml", &[&path[..], &["--out", "g.tuml"]].concat());
    assert_eq!(status, 0, "{err}");
    assert!(
        err.contains("qed gen local --model MODEL (of shop)"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("g.tuml")).unwrap(),
        base.replace("one", "ours")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
