//! Command cartridges (step 49): `qed gen PROFILE --model MODEL` runs a
//! program named in the profile, with the model and the profile as JSON on
//! its standard input, and writes the files it answers, text or bytes.
//! Programs that are not deterministic, take too long, write outside the
//! output or refuse the model are refused. A profile kept anywhere is read
//! by `qed check --profile-file` as by `qed gen --profile-file`. Needs
//! python3 and the Lean gate; skipped without them.

use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// A program that lists the instances of the model, one per line, and
/// writes a small binary file; `mode` makes it misbehave.
const PROGRAM: &str = r#"
import base64, json, os, sys, time
mode = sys.argv[1]
request = json.load(sys.stdin)
if mode == "own":
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "answer.txt")) as f:
        answer = f.read()
    if answer == "fail":
        sys.exit("no plates today")
    sys.stdout.write(answer)
    sys.exit()
assert request["format"] == "qed.command.v1"
model = request["model"]
names = [i["class"] + " " + i["name"] for i in model["instances"]]
if mode == "clock":
    names.append(str(time.time_ns()))
if mode == "slow":
    time.sleep(10)
files = [
    {"path": "instances.txt", "text": "\n".join(names) + "\n"},
    {"path": "plates/cover.bin", "base64": base64.b64encode(bytes(range(256))).decode()},
]
if mode == "escape":
    files.append({"path": "../outside.txt", "text": "no"})
refusals = []
if mode == "refuse":
    refusals.append({"element": "Courtyard", "reason": "the plates need a site plan"})
json.dump({"format": "qed.command.v1", "files": files, "refusals": refusals}, sys.stdout)
"#;

fn gate() -> Option<String> {
    let g = std::env::var("QED_CHECK")
        .ok()
        .unwrap_or_else(|| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    Path::new(&g).exists().then_some(g)
}

/// A directory with the house models, the program and a profile running it
/// in `mode`, with extra settings.
fn project(mode: &str, settings: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qed-commands-{mode}-{}-{}",
        settings.len(),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    for m in ["house", "home", "patterns"] {
        std::fs::copy(
            format!("{ROOT}/model/domain/{m}.tuml"),
            dir.join(format!("{m}.tuml")),
        )
        .unwrap();
    }
    std::fs::write(dir.join("plates.py"), PROGRAM).unwrap();
    std::fs::write(
        dir.join("profiles/plates.toml"),
        format!(
            "name = \"plates\"\ncartridges = [\"plates\"]\n\n[commands.plates]\nprogram = [\"python3\", \"plates.py\", \"{mode}\"]\n{settings}"
        ),
    )
    .unwrap();
    dir
}

fn generate(dir: &Path, gate: &str, extra: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["gen", "plates", "--model", "home.tuml", "--out", "out"])
        .args(extra)
        .current_dir(dir)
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

fn ready() -> Option<String> {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 not found");
        return None;
    }
    let g = gate();
    if g.is_none() {
        eprintln!("skipped: the Lean gate is not built");
    }
    g
}

#[test]
fn a_command_writes_text_and_bytes_and_check_compares_them() {
    let Some(gate) = ready() else { return };
    let dir = project("good", "");
    let (ok, out) = generate(&dir, &gate, &[]);
    assert!(ok, "{out}");
    let listed = std::fs::read_to_string(dir.join("out/plates/instances.txt")).unwrap();
    assert!(listed.contains("House Courtyard\n"), "{listed}");
    assert!(listed.contains("Partition Divider\n"), "{listed}");
    let bytes = std::fs::read(dir.join("out/plates/plates/cover.bin")).unwrap();
    assert_eq!(bytes, (0..=255).collect::<Vec<u8>>());
    let (ok, out) = generate(&dir, &gate, &["--check"]);
    assert!(ok, "{out}");
    std::fs::write(dir.join("out/plates/plates/cover.bin"), b"edited").unwrap();
    let (ok, out) = generate(&dir, &gate, &["--check"]);
    assert!(!ok && out.contains("cover.bin"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn programs_that_misbehave_are_refused() {
    let Some(gate) = ready() else { return };
    for (mode, settings, says) in [
        ("clock", "", "is not deterministic"),
        ("slow", "timeout_seconds = 1\n", "took more than 1 seconds"),
        ("escape", "", "is not a relative path inside the output"),
        ("refuse", "", "Courtyard: the plates need a site plan"),
    ] {
        let dir = project(mode, settings);
        let (ok, out) = generate(&dir, &gate, &[]);
        assert!(!ok, "{mode}: {out}");
        assert!(out.contains(says), "{mode}: {out}");
        assert!(!dir.join("out").exists(), "{mode}: nothing is written");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_rerun_on_check_only_runs_once_otherwise() {
    let Some(gate) = ready() else { return };
    let dir = project("clock", "rerun = \"on-check\"\n");
    let (ok, out) = generate(&dir, &gate, &[]);
    assert!(ok, "{out}");
    let (ok, out) = generate(&dir, &gate, &["--check"]);
    assert!(!ok && out.contains("is not deterministic"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_reports_the_refusals_of_a_profile_kept_anywhere() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-check-profile-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
    std::fs::write(
        dir.join("box.tuml"),
        "Model Boxes, version 1.\n\nA Box has:\n> A box.\n  - size: integer from 0 to 9\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("elsewhere/store.toml"),
        "name = \"store\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n",
    )
    .unwrap();
    let check = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_qed"))
            .args(["check", "box.tuml"])
            .args(extra)
            .current_dir(&dir)
            .env("QED_CHECK", &gate)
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
    };
    let (ok, out) = check(&[]);
    assert!(ok, "{out}");
    let (ok, out) = check(&["--profile-file", "elsewhere/store.toml"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("Gen.python-firestore") && out.contains("the class has no key"),
        "{out}"
    );
    let (ok, out) = check(&["--profile-file", "elsewhere/missing.toml"]);
    assert!(!ok && out.contains("elsewhere/missing.toml"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What is wrong in an answer is told, and nothing of it is written.
#[test]
fn an_answer_that_is_wrong_is_told() {
    let Some(gate) = ready() else { return };
    let dir = project("own", "");
    let whole = |rest: &str| format!(r#"{{"format": "qed.command.v1", {rest}}}"#);
    let file = |f: &str| whole(&format!(r#""files": [{f}]"#));
    for (answer, says) in [
        ("fail".to_string(), "no plates today"),
        ("plates".into(), "the output is not one JSON object: "),
        ("[]".into(), "the output is not one JSON object"),
        (
            r#"{"format": "v2", "files": []}"#.into(),
            "the output's format is not \"qed.command.v1\"",
        ),
        (
            whole(r#""refusals": []"#),
            "the output has no \"files\" list",
        ),
        (
            whole(r#""files": [], "refusals": "no""#),
            "\"refusals\" is a list",
        ),
        (
            whole(r#""files": [], "refusals": [{"element": "Courtyard"}]"#),
            "a refusal is an object with an \"element\" and a \"reason\"",
        ),
        (file(r#"{"text": "a"}"#), "a file has no path"),
        (
            file(r#"{"path": "b"}"#),
            "b: give either \"text\" or \"base64\", as text",
        ),
        (
            file(r#"{"path": "c", "text": "c", "base64": "Yw=="}"#),
            "c: give either",
        ),
        (file(r#"{"path": "d", "base64": "Zg"}"#), "d: bad base64"),
        (file(r#"{"path": "e", "base64": "Zg=?"}"#), "e: bad base64"),
        (
            file(r#"{"path": "f", "base64": "Zg==Zg=="}"#),
            "f: bad base64",
        ),
        (file(r#"{"path": "g", "base64": "Z==="}"#), "g: bad base64"),
        (
            file(r#"{"path": "a", "text": "1"}, {"path": "a", "text": "2"}"#),
            "a is written twice",
        ),
    ] {
        std::fs::write(dir.join("answer.txt"), &answer).unwrap();
        let (ok, out) = generate(&dir, &gate, &[]);
        assert!(!ok && out.contains(says), "{answer}: no {says} in {out}");
        assert!(!dir.join("out").exists(), "{answer}: nothing is written");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
