//! The grammar gate (step 54a): qed's own grammars, in plain BNF, pass it,
//! and a broken grammar is refused with each rule it breaks. Needs the Lean
//! gate; skipped without it.

use std::path::Path;
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn gate() -> Option<String> {
    let g = format!("{ROOT}/lean/.lake/build/bin/qed-check");
    Path::new(&g).exists().then_some(g)
}

fn qed(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap()
}

#[test]
fn qeds_own_grammars_pass() {
    if gate().is_none() {
        eprintln!("skipped: no Lean gate");
        return;
    }
    for kind in ["model", "patch", "target", "transformation"] {
        let out = qed(&["grammar", kind, "--check"]);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{kind}: {text}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(text.starts_with(&format!("grammar {kind}: ")), "{text}");
        assert!(!text.contains("derives no text"), "{text}");
    }
}

/// Alf's printing grammar (step 54c) passes, written back canonically
/// with the one choice that needs two words listed.
#[test]
fn alfs_printing_grammar_passes() {
    if gate().is_none() {
        eprintln!("skipped: no Lean gate");
        return;
    }
    let out = qed(&["grammar", "model/grammar/alf.ebnf", "--check"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("in 1 rule:\n  member.2: NAME\n"), "{text}");
    let printed = qed(&["grammar", "model/grammar/alf.ebnf"]);
    assert!(
        String::from_utf8_lossy(&printed.stdout)
            .starts_with("namespace = [ DOCUMENTATION ] \"package\" NAME")
    );
}

#[test]
fn the_bnf_form_is_canonical_json() {
    let out = qed(&["grammar", "target", "--format", "bnf"]);
    assert!(out.status.success());
    let g: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(g["name"], "target");
    let productions = g["productions"].as_array().unwrap();
    assert!(productions.iter().any(|p| p["lhs"] == g["start"]));
    assert!(
        g["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t == "\"Target\"")
    );
}

#[test]
fn a_broken_grammar_is_refused_with_every_rule_it_breaks() {
    let Some(gate) = gate() else {
        eprintln!("skipped: no Lean gate");
        return;
    };
    // `s` names `missing`; `island` is never reached; `X` is a terminal and
    // a rule; a use `island` → `s` that no production makes; the start is
    // not a rule.
    let broken = r#"{"name":"broken","productions":[{"lhs":"s","rhs":["a","missing","X"]},{"lhs":"island","rhs":["a"]},{"lhs":"X","rhs":["a"]}],"start":"top","terminals":["X","a"],"uses":[{"used":"s","user":"island"},{"used":"missing","user":"s"}]}"#;
    let file = std::env::temp_dir().join(format!("qed-broken-grammar-{}.json", std::process::id()));
    std::fs::write(&file, broken).unwrap();
    let out = Command::new(gate)
        .arg("--grammar")
        .arg(&file)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&file);
    assert_eq!(out.status.code(), Some(1));
    let found: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    let rules: Vec<(&str, &str)> = found
        .iter()
        .map(|d| (d["rule"].as_str().unwrap(), d["element"].as_str().unwrap()))
        .collect();
    for expected in [
        ("G.Start", "broken"),
        ("G.Undefined", "s"),
        ("G.Terminal", "X"),
        ("G.Uses", "broken"),
        ("G.Unreachable", "island"),
    ] {
        assert!(rules.contains(&expected), "{expected:?} not in {rules:?}");
    }
}
