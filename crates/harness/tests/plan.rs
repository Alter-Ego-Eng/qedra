//! `qed plan` and `qed apply` of a kept plan (step 64a), with the Lean gate,
//! on the project of `model/fixtures/owners` with generated files. Every
//! recorded session is planned and applied by `scripts/check-plans.sh`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const MODEL: &str = "model/infusion.tuml";

struct Clinic(PathBuf);

impl Drop for Clinic {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gate() -> Option<String> {
    let g = std::env::var("QED_CHECK")
        .ok()
        .unwrap_or_else(|| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    let there = Path::new(&g).exists();
    if !there {
        eprintln!("skipped: the Lean gate is not built");
    }
    there.then_some(g)
}

impl Clinic {
    fn new(name: &str, policy: Option<&str>) -> Clinic {
        let dir = std::env::temp_dir().join(format!("qed-plan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("model")).unwrap();
        std::fs::create_dir_all(dir.join("profiles")).unwrap();
        for f in [MODEL, "model/drugs.tuml"] {
            std::fs::copy(format!("{ROOT}/model/fixtures/owners/{f}"), dir.join(f)).unwrap();
        }
        std::fs::copy(
            format!("{ROOT}/profiles/types.toml"),
            dir.join("profiles/types.toml"),
        )
        .unwrap();
        if let Some(enforcement) = policy {
            let text = std::fs::read_to_string(format!("{ROOT}/model/fixtures/owners/owners.tuml"))
                .unwrap()
                .replace(
                    "enforcement: Refuses",
                    &format!("enforcement: {enforcement}"),
                );
            std::fs::write(dir.join("owners.tuml"), text).unwrap();
        }
        let c = Clinic(dir);
        assert_eq!(c.qed(&["gen", "types", "--model", MODEL]).0, 0);
        let new = c.read(MODEL).replace("300", "400");
        assert_ne!(new, c.read(MODEL));
        c.write("new.tuml", &new);
        c
    }

    fn qed(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_qed"))
            .args(args)
            .current_dir(&self.0)
            .env("QED_CHECK", gate().unwrap())
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).unwrap();
    }

    fn kept(&self) -> Value {
        serde_json::from_str(&self.read("plan.json")).unwrap()
    }
}

#[test]
fn a_kept_plan_is_applied_as_it_was_read_and_once() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("kept", None);
    let (status, said, told) = c.qed(&["plan", MODEL, "new.tuml", "--out", "plan.json"]);
    assert_eq!(status, 0, "{said}{told}");
    assert!(told.contains("qed apply plan.json"), "{told}");
    assert!(said.contains("accepts values never seen before"), "{said}");
    assert!(said.contains("generated files"), "{said}");
    let (status, page, _) = c.qed(&["plan", MODEL, "new.tuml", "--format", "markdown"]);
    assert_eq!(status, 0);
    assert!(page.contains("**Generated files:**"), "{page}");
    let (status, json, _) = c.qed(&["plan", MODEL, "new.tuml", "--format", "json"]);
    let json: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(status, 0);
    assert_eq!(
        (&json["command"], &json["passes"]),
        (&"plan".into(), &true.into())
    );
    assert_eq!(json["plan"], c.kept());
    assert!(said.starts_with(json["summary"].as_str().unwrap()));

    let files: Vec<String> = json["plan"]["profiles"][0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_string())
        .collect();
    assert!(!files.is_empty());
    let (status, said, _) = c.qed(&["apply", "plan.json"]);
    assert_eq!(status, 0, "{said}");
    for f in &files {
        assert!(said.contains(&format!("wrote {f}\n")), "{f}: {said}");
    }
    assert_eq!(c.read(MODEL), c.read("new.tuml"));
    assert_eq!(c.qed(&["gen", "types", "--model", MODEL, "--check"]).0, 0);
    // Now the model is another one.
    let (status, _, told) = c.qed(&["apply", "plan.json"]);
    assert_eq!(status, 1);
    assert!(
        told.contains("the model model/infusion.tuml has changed"),
        "{told}"
    );
}

#[test]
fn what_has_changed_since_a_plan_is_told_and_nothing_is_written() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("since", Some("Warns"));
    assert_eq!(
        c.qed(&["plan", MODEL, "new.tuml", "--out", "plan.json"]).0,
        4
    );
    let model = c.read(MODEL);
    let refused = |what: &str| {
        let (status, _, told) = c.qed(&["apply", "plan.json"]);
        assert_eq!(status, 1, "{told}");
        assert!(told.contains(what), "{what}: {told}");
        assert_eq!(c.read(MODEL), model);
    };
    let changed = |file: &str, more: &str, what: &str| {
        let was = c.read(file);
        c.write(file, &(was.clone() + more));
        refused(what);
        c.write(file, &was);
    };
    changed(
        "profiles/types.toml",
        "\n# later\n",
        "the profile types has changed",
    );
    changed(
        "model/drugs.tuml",
        "\nA Shelf has:\n  - hue: integer from 0 to 9, initially 0\n",
        "the model Drugs has changed",
    );
    changed(
        "owners.tuml",
        "\nThe Person Zoe has:\n  - account: \"zoe\"\n",
        "the policy of the project has changed",
    );
    let file = c.kept()["profiles"][0]["files"][0]["path"]
        .as_str()
        .unwrap()
        .to_string();
    changed(&file, "\n# edited\n", "the generated files have changed");
    // A plan that somebody edited.
    let kept = c.read("plan.json");
    for (from, to, what) in [
        ("\"interface\": false", "\"interface\": true", "edited"),
        (
            "\"version\": \"",
            "\"version\": \"9",
            "it was made by qed 9",
        ),
        ("integer from 0 to 400", "integer from 0 to 4000", "edited"),
        (MODEL, "../elsewhere.tuml", ""),
    ] {
        assert!(kept.contains(from), "{from}");
        c.write("plan.json", &kept.replace(from, to));
        let (status, _, told) = c.qed(&["apply", "plan.json"]);
        assert_eq!(status, 1, "{told}");
        assert!(told.contains(what), "{what}: {told}");
        assert_eq!(c.read(MODEL), model);
    }
    c.write("plan.json", &kept);
    // Warned, and applied.
    let (status, _, told) = c.qed(&["apply", "plan.json"]);
    assert_eq!(status, 0, "{told}");
    assert!(told.contains("policy: "), "{told}");
}

#[test]
fn a_plan_that_waits_for_an_approval_is_applied_with_it() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("waits", Some("Refuses"));
    let (status, said, _) = c.qed(&["plan", MODEL, "new.tuml", "--out", "plan.json"]);
    assert_eq!(status, 4, "{said}");
    assert!(said.contains("It cannot be applied yet"), "{said}");
    assert!(said.contains("two for Dosing"), "{said}");
    let (status, _, told) = c.qed(&["apply", "plan.json"]);
    assert_eq!(status, 4, "{told}");
    let record = |command: &str, by: &str| {
        let all = [
            command,
            MODEL,
            "new.tuml",
            "--approvals",
            "a.tuml",
            "--by",
            by,
        ];
        let (status, said, told) = c.qed(&all);
        assert_eq!(status, 0, "{said}{told}");
        said
    };
    let said = record("propose", "ben");
    let change = c.kept()["change"].as_str().unwrap().to_string();
    assert!(said.contains(&change), "{change} is not in {said}");
    record("approve", "ada");
    record("approve", "carla");
    let (status, _, told) = c.qed(&["apply", "plan.json", "--approvals", "a.tuml"]);
    assert_eq!(status, 0, "{told}");
    assert_eq!(c.read(MODEL), c.read("new.tuml"));
}

#[test]
fn a_change_that_is_refused_is_planned_and_not_applied() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("refused", None);
    c.write(
        "bad.tpatch",
        "Patch for Infusion, version 1.\n\nRemove Treatmen.\n",
    );
    let (status, said, _) = c.qed(&["plan", MODEL, "bad.tpatch", "--out", "plan.json"]);
    assert_eq!(status, 1);
    assert!(said.starts_with("This change is refused"), "{said}");
    assert_eq!(c.qed(&["apply", "plan.json"]).0, 1);
    c.write(
        "no.tpatch",
        "This cannot be done, because:\n> nobody knows.\n",
    );
    assert_eq!(c.qed(&["plan", MODEL, "no.tpatch"]).0, 3);
    // One of two patches does not hold: the plan is of the other.
    c.write(
        "note.tpatch",
        "Patch for Infusion, version 1.\n\nAdd:\n  A Treatment has:\n    - ward: optional text of at most 20 characters\n",
    );
    let (status, said, told) = c.qed(&[
        "plan",
        MODEL,
        "note.tpatch",
        "bad.tpatch",
        "--out",
        "plan.json",
    ]);
    assert_eq!(status, 1, "{said}{told}");
    assert!(
        said.contains("One of the two patches is left out"),
        "{said}"
    );
    assert_eq!(c.qed(&["apply", "plan.json"]).0, 0);
    assert!(c.read(MODEL).contains("ward"));
}

/// The tool of the MCP server: the same text, which calls the patch by no file
/// of the server's own.
#[test]
fn an_agent_gets_the_plan_of_its_patch() {
    use std::io::Write;
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("agent", None);
    let patch = "Patch for Infusion, version 1.\n\nRemove from a Treatment:\n  - note\n";
    let call = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "plan", "arguments": {"model": MODEL, "patch": patch, "profiles": ["types"]}},
    });
    let mut server = Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("mcp")
        .current_dir(&c.0)
        .env("QED_CHECK", gate().unwrap())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(server.stdin.take().unwrap(), "{call}").unwrap();
    let out = server.wait_with_output().unwrap();
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Stored data is lost with the attribute \"note\" of Treatment.\n"),
        "{text}"
    );
    assert!(!text.contains("qed-mcp-"), "{text}");
    assert!(c.read(MODEL).contains("note:"));
}
