//! Cartridges outside qed (step 50): a project keeps its model, its profile
//! and its command cartridge in its own repository, runs `qed gen
//! --profile-file` from anywhere (`{profile_dir}`), pins the program by its
//! SHA-256, and checks it with `qed command-test`, which reports every rule
//! of `qed.command.v1` the program breaks. Needs python3 and the Lean gate
//! (`QED_CHECK`, or the in-tree build); skipped without them.

use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// A program that lists the instances of the model; `mode` makes it
/// misbehave.
const PROGRAM: &str = r#"
import json, sys, time
mode = sys.argv[1]
request = json.load(sys.stdin)
names = [i["class"] + " " + i["name"] for i in request["model"]["instances"]]
if mode == "clock":
    names.append(str(time.time_ns()))
files = [{"path": "instances.txt", "text": "\n".join(names) + "\n"}]
if mode == "escape":
    files.append({"path": "../outside.txt", "text": "no"})
if mode == "twice":
    files.append({"path": "instances.txt", "text": "again"})
refusals = []
if mode == "refuse":
    refusals.append({"element": "Courtyard", "reason": "the plates need a site plan"})
if mode == "refuse-nothing":
    refusals.append({"element": "Nowhere", "reason": "no such element"})
out = {"format": "qed.command.v0" if mode == "format" else "qed.command.v1",
       "files": files, "refusals": refusals}
if mode == "extra":
    out["notes"] = "ignored"
json.dump(out, sys.stdout)
"#;

fn ready() -> Option<String> {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 not found");
        return None;
    }
    let g = std::env::var("QED_CHECK")
        .ok()
        .unwrap_or_else(|| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    if Path::new(&g).exists() {
        Some(g)
    } else {
        eprintln!("skipped: the Lean gate is not built");
        None
    }
}

/// Another project's repository: `models/` with the house models,
/// `cartridges/plates.py`, and `qed/plates.toml` naming the program from
/// the profile's directory, with extra settings; and an empty `elsewhere/`
/// to run qed from.
fn project(name: &str, mode: &str, settings: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-protocol-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["models", "cartridges", "qed", "elsewhere"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for m in ["house", "home", "patterns"] {
        std::fs::copy(
            format!("{ROOT}/model/domain/{m}.tuml"),
            dir.join(format!("models/{m}.tuml")),
        )
        .unwrap();
    }
    std::fs::write(dir.join("cartridges/plates.py"), PROGRAM).unwrap();
    std::fs::write(
        dir.join("qed/plates.toml"),
        format!(
            "name = \"plates\"\ncartridges = [\"plates\"]\n\n[commands.plates]\nprogram = [\"python3\", \"{{profile_dir}}/../cartridges/plates.py\", \"{mode}\"]\n{settings}"
        ),
    )
    .unwrap();
    dir
}

/// Run qed from `elsewhere/`, with paths relative to the project.
fn qed(dir: &Path, gate: &str, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(dir.join("elsewhere"))
        .env("QED_CHECK", gate)
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

const GEN: [&str; 7] = [
    "gen",
    "--profile-file",
    "../qed/plates.toml",
    "--model",
    "../models/home.tuml",
    "--out",
    "../out",
];

#[test]
fn a_profile_outside_qed_generates_from_any_directory() {
    let Some(gate) = ready() else { return };
    let dir = project("travel", "good", "");
    let (ok, out) = qed(&dir, &gate, &GEN);
    assert!(ok, "{out}");
    let listed = std::fs::read_to_string(dir.join("out/plates/instances.txt")).unwrap();
    assert!(listed.contains("House Courtyard\n"), "{listed}");
    let (ok, out) = qed(&dir, &gate, &[&GEN[..], &["--check"]].concat());
    assert!(ok, "{out}");
    std::fs::write(dir.join("out/plates/instances.txt"), "edited").unwrap();
    let (ok, out) = qed(&dir, &gate, &[&GEN[..], &["--check"]].concat());
    assert!(
        !ok && out.contains("--profile-file ../qed/plates.toml"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The SHA-256 of a file, by `sha256sum` or Python.
fn sha256(file: &Path) -> String {
    let out = Command::new("python3")
        .args([
            "-c",
            "import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())",
        ])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn a_pinned_program_runs_only_with_its_hash() {
    let Some(gate) = ready() else { return };
    let dir = project("pin", "good", "");
    let hash = sha256(&dir.join("cartridges/plates.py"));
    let profile = std::fs::read_to_string(dir.join("qed/plates.toml")).unwrap();
    let pin = |h: &str| {
        std::fs::write(
            dir.join("qed/plates.toml"),
            format!(
                "{profile}pinned = \"{{profile_dir}}/../cartridges/plates.py\"\nsha256 = \"{h}\"\n"
            ),
        )
        .unwrap();
    };
    pin(&hash);
    let (ok, out) = qed(&dir, &gate, &GEN);
    assert!(ok, "{out}");
    let other = "0".repeat(64);
    pin(&other);
    let (ok, out) = qed(&dir, &gate, &GEN);
    assert!(!ok, "{out}");
    assert!(out.contains("is not the pinned program"), "{out}");
    assert!(out.contains(&format!("sha256 = \"{hash}\"")), "{out}");
    let (ok, out) = qed(
        &dir,
        &gate,
        &[
            "command-test",
            "--profile-file",
            "../qed/plates.toml",
            "--model",
            "../models/home.tuml",
        ],
    );
    assert!(!ok && out.contains("error[command.pinned]"), "{out}");
    // A hash of the interpreter's name pins nothing: name the file.
    std::fs::write(
        dir.join("qed/plates.toml"),
        format!("{profile}sha256 = \"{hash}\"\n"),
    )
    .unwrap();
    let (ok, out) = qed(&dir, &gate, &GEN);
    assert!(!ok && out.contains("name the file with `pinned`"), "{out}");
    std::fs::write(
        dir.join("qed/plates.toml"),
        format!("{profile}sha256 = \"ABC\"\n"),
    )
    .unwrap();
    let (ok, out) = qed(&dir, &gate, &GEN);
    assert!(
        !ok && out.contains("64 lower-case hexadecimal digits"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

fn command_test(dir: &Path, gate: &str, json: bool) -> (bool, String) {
    let mut args = vec![
        "command-test",
        "--profile-file",
        "../qed/plates.toml",
        "--model",
        "../models/home.tuml",
    ];
    if json {
        args.extend(["--format", "json"]);
    }
    qed(dir, gate, &args)
}

#[test]
fn the_conformance_test_passes_a_good_program() {
    let Some(gate) = ready() else { return };
    let dir = project("test-good", "good", "rerun = \"on-check\"\n");
    let (ok, out) = command_test(&dir, &gate, false);
    assert!(ok, "{out}");
    assert!(
        out.contains("plates: conforms to qed.command.v1 (1 files, two runs identical)"),
        "{out}"
    );
    let (ok, out) = command_test(&dir, &gate, true);
    assert!(ok, "{out}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["passed"], true);
    assert_eq!(report["commands"][0]["files"], 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_conformance_test_names_each_rule_broken() {
    let Some(gate) = ready() else { return };
    for (mode, rules, passes) in [
        ("clock", &["command.deterministic"][..], false),
        ("escape", &["command.path"][..], false),
        ("twice", &["command.duplicate"][..], false),
        ("format", &["command.format"][..], false),
        ("refuse", &["command.refusal"][..], false),
        (
            "refuse-nothing",
            &["command.refusal", "command.refusal-element"][..],
            false,
        ),
        ("extra", &["command.unknown-field"][..], true),
    ] {
        let dir = project(&format!("test-{mode}"), mode, "");
        let (ok, out) = command_test(&dir, &gate, true);
        assert_eq!(ok, passes, "{mode}: {out}");
        // The report on standard output, then the error on standard error.
        let report: serde_json::Value = serde_json::Deserializer::from_str(&out)
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        let found: Vec<&str> = report["commands"][0]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["rule"].as_str().unwrap())
            .collect();
        for rule in rules {
            assert!(found.contains(rule), "{mode}: {out}");
        }
        if mode == "refuse" {
            assert!(!found.contains(&"command.refusal-element"), "{out}");
        }
        let (_, text) = command_test(&dir, &gate, false);
        assert!(text.contains(&format!("[{}]", rules[0])), "{mode}: {text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn the_schemas_of_the_protocol_are_published() {
    for (file, required) in [
        (
            "command-input.v1.schema.json",
            &["format", "cartridge", "model", "profile"][..],
        ),
        ("command-output.v1.schema.json", &["format", "files"][..]),
    ] {
        let text = std::fs::read_to_string(format!("{ROOT}/docs/reference/{file}")).unwrap();
        let schema: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(schema["properties"]["format"]["const"], "qed.command.v1");
        assert_eq!(schema["required"], serde_json::json!(required), "{file}");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["schema", "--dir", "docs/reference", "--check"])
        .current_dir(ROOT)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
