//! The commands that print or check reference material (`qed rules`,
//! `language`, `schema`, `grammar`, `view`) and the test of a cartridge kept
//! outside qed: what is stale is named, a wrong use says what to write, and
//! nothing is written by a check. That what they print is what is committed
//! is checked in CI.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn qed(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap()
}

/// What a command that passes prints.
fn prints(args: &[&str]) -> String {
    let out = qed(args);
    let told = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {told}");
    String::from_utf8(out.stdout).unwrap()
}

/// What a command that fails says, in both of its outputs.
fn fails(args: &[&str]) -> String {
    let out = qed(args);
    let told = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{args:?} passes: {told}");
    told.into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-reference-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn gate() -> bool {
    Path::new(ROOT)
        .join("lean/.lake/build/bin/qed-check")
        .exists()
}

#[test]
fn a_wrong_use_says_what_to_write() {
    for (args, said) in [
        (
            &["rules", "--format", "html"][..],
            "use text, json or markdown",
        ),
        (&["rules", "--format"], "--format needs a value"),
        (&["rules", "--docs"], "--docs needs a file"),
        (&["rules", "all"], "unexpected argument \"all\""),
        (&["rules", "--docs", "no/such.md"], "no/such.md: "),
        (
            &["language", "--format", "vim"],
            "use json, textmate or editor",
        ),
        (&["language", "--format"], "--format needs a value"),
        (&["language", "now"], "unexpected argument \"now\""),
        (
            &["grammar", "sentence"],
            "use model, patch, target or transformation",
        ),
        (
            &["grammar", "model", "--format", "yacc"],
            "use ebnf, gbnf, lark, bnf or json-schema",
        ),
        (
            &["grammar", "model", "--format", "json-schema"],
            "only a patch has a JSON Schema form",
        ),
        (
            &["grammar", "model", "--formats", "bnf"],
            "unexpected argument \"--formats\"",
        ),
        (&["grammar", "no/such.ebnf"], "no/such.ebnf: "),
        (
            &[
                "grammar",
                "model/grammar/sql.print.ebnf",
                "--format",
                "gbnf",
            ],
            "use ebnf or bnf",
        ),
        (
            &["view", "model/domain/pump.tuml", "--target", "cobol"],
            "use c, rust, systemverilog, wit or lean",
        ),
    ] {
        let told = fails(args);
        assert!(told.contains(said), "{args:?}: {told}");
    }
}

#[test]
fn the_rules_are_told_in_three_forms() {
    let text = prints(&["rules"]);
    let json: serde_json::Value =
        serde_json::from_str(&prints(&["rules", "--format", "json"])).unwrap();
    let rules = json.as_array().unwrap();
    assert!(rules.len() > 100, "{}", rules.len());
    let markdown = prints(&["rules", "--format", "markdown"]);
    for rule in rules {
        let code = rule["rule"].as_str().unwrap();
        let line = text
            .lines()
            .find(|l| l.split_whitespace().next() == Some(code))
            .unwrap_or_else(|| panic!("{code} is not in the text"));
        let severity = rule["severity"].as_str().unwrap().to_lowercase();
        assert!(line.contains(&severity), "{line}");
        assert!(markdown.contains(&format!("`{code}`")), "{code}");
    }
}

/// The tables of a document are written again between their marks, and the
/// rest stays; a check writes nothing.
#[test]
fn stale_tables_of_rules_are_found_and_written_again() {
    let file = scratch("rules").join("rules.md");
    let name = file.to_str().unwrap();
    let right =
        std::fs::read_to_string(Path::new(ROOT).join("docs/reference/diagnostics.md")).unwrap();
    let mut own = right
        .lines()
        .skip_while(|l| !l.starts_with("<!-- qed rules "));
    let row = own.find(|l| l.starts_with("| `")).unwrap();
    let stale = right.replacen(&format!("{row}\n"), "", 1) + "\nMine.\n";
    std::fs::write(&file, &stale).unwrap();
    let told = fails(&["rules", "--docs", name, "--check"]);
    assert!(
        told.contains(&format!("run `qed rules --docs {name}`")),
        "{told}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), stale);
    prints(&["rules", "--docs", name]);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("{right}\nMine.\n")
    );
    prints(&["rules", "--docs", name, "--check"]);
}

#[test]
fn stale_schemas_are_named() {
    let dir = scratch("schema");
    let name = dir.to_str().unwrap();
    let wrote = prints(&["schema", "--dir", name]);
    let files: Vec<&str> = wrote
        .lines()
        .filter_map(|l| l.strip_prefix("wrote "))
        .collect();
    assert!(files.len() > 1, "{wrote}");
    prints(&["schema", "--dir", name, "--check"]);
    std::fs::write(files[0], "{}").unwrap();
    std::fs::remove_file(files[1]).unwrap();
    let told = fails(&["schema", "--dir", name, "--check"]);
    assert!(told.contains(files[0]) && told.contains(files[1]), "{told}");
    assert!(!Path::new(files[1]).exists(), "a check writes nothing");
}

/// Each form of a grammar that a tool reads names the rule it starts with.
#[test]
fn a_grammar_is_printed_in_each_form() {
    for (format, start) in [("gbnf", "root ::="), ("lark", "start:"), ("ebnf", "=")] {
        let text = prints(&["grammar", "patch", "--format", format]);
        assert!(text.contains(start), "{format}: {}", &text[..200]);
    }
    let bnf: serde_json::Value =
        serde_json::from_str(&prints(&["grammar", "patch", "--format", "bnf"])).unwrap();
    assert!(bnf["productions"].as_array().unwrap().len() > 100);
    // A grammar of one's own, written back as qed writes it: a fixed point.
    let file = scratch("grammar").join("own.ebnf");
    let text = prints(&["grammar", "model/grammar/sql.print.ebnf"]);
    std::fs::write(&file, &text).unwrap();
    assert_eq!(prints(&["grammar", file.to_str().unwrap()]), text);
}

/// The view that fixed-size targets are generated from, and its procedures.
#[test]
fn a_model_is_viewed_as_a_target_has_it() {
    let view = |more: &[&str]| -> serde_json::Value {
        let args = [&["view", "model/domain/pump.tuml", "--target", "c"], more].concat();
        serde_json::from_str(&prints(&args)).unwrap()
    };
    assert!(view(&[]).is_object());
    assert_ne!(view(&["--procedures"]), view(&[]));
    // A text without a length has no fixed size.
    let file = scratch("view").join("long.tuml");
    std::fs::write(
        &file,
        "Model Long, version 1.\n\nA Note has:\n  - words: text\n",
    )
    .unwrap();
    let told = fails(&["view", file.to_str().unwrap(), "--target", "c"]);
    assert!(told.contains("long.tuml: "), "{told}");
}

/// A copy of the example project, changed in one file.
fn project(name: &str, file: &str, from: &str, to: &str) -> String {
    let dir = scratch(name);
    let own = Path::new(ROOT).join("examples/exchange");
    for part in [
        "exchange.toml",
        "transformations/to-catalogue.tuml",
        "grammars/catalogue.print.ebnf",
        "fixed/FORMAT.txt",
        "models/market.tuml",
        "metamodels/options.tuml",
        "metamodels/catalogue.tuml",
    ] {
        let mut text = std::fs::read_to_string(own.join(part)).unwrap();
        if part == file {
            assert!(text.contains(from), "{file} has no {from}");
            text = text.replacen(from, to, 1);
        }
        let at = dir.join(part);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    dir.to_str().unwrap().to_string()
}

/// `qed cartridge-test` on a project, with more arguments.
fn cartridge_test(dir: &str, more: &[&str]) -> (bool, String) {
    let profile = format!("{dir}/exchange.toml");
    let model = format!("{dir}/models/market.tuml");
    let args = [
        &[
            "cartridge-test",
            "--profile-file",
            &profile,
            "--model",
            &model,
        ],
        more,
    ]
    .concat();
    let out = qed(&args);
    let told = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    (out.status.success(), told.into_owned())
}

#[test]
fn a_cartridge_kept_outside_is_tested_part_by_part() {
    if !gate() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let dir = project("outside", "", "", "");
    let (passed, told) = cartridge_test(&dir, &[]);
    assert!(passed, "{told}");
    assert!(
        told.contains("catalogue: every part passes its checks (2 files, two runs identical)"),
        "{told}"
    );
    let (passed, told) = cartridge_test(&dir, &["--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&told).unwrap();
    assert!(passed && report["passed"] == true, "{told}");
    assert_eq!(report["format"], "qed.cartridge-test.v1");
    assert_eq!(report["cartridges"][0]["files"], 2);
    // One that the profile does not have, and a profile that has none.
    let (passed, told) = cartridge_test(&dir, &["--cartridge", "atlas"]);
    assert!(!passed, "{told}");
    assert!(
        told.contains("profile `exchange` has no outside cartridge `atlas`"),
        "{told}"
    );
    let told = fails(&[
        "cartridge-test",
        "types",
        "--model",
        "model/domain/shop.tuml",
    ]);
    assert!(
        told.contains("profile `types` has no outside cartridges"),
        "{told}"
    );
    // A part with a fault is named, as text and as JSON, and it does not pass.
    let dir = project(
        "outside-fault",
        "grammars/catalogue.print.ebnf",
        "returns Catalogue",
        "returns Atlas",
    );
    let (passed, told) = cartridge_test(&dir, &[]);
    assert!(!passed, "{told}");
    assert!(
        told.contains("catalogue: error[") && told.contains("Atlas"),
        "{told}"
    );
    assert!(
        told.contains("an outside cartridge does not pass"),
        "{told}"
    );
    let (passed, told) = cartridge_test(&dir, &["--format", "json"]);
    assert!(!passed && told.contains("\"passed\": false"), "{told}");
}
