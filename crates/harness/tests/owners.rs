//! Where changes come in (steps 61f, 63d): `qed may`, `qed apply`, `qed
//! change` and the tools of agents ask the policy of the project, on the
//! project of `model/fixtures/owners`. Needs the Lean gate; skipped without.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const INFUSION: &str = "model/infusion.tuml";
const PATCH: &str = "Patch for Infusion, version 1.

Replace:
  A Treatment has:
    - patient name: text of at most 80 characters, personal data
    - rate: integer from 0 to 400, initially 0
      > Millilitres per hour.
    - volume left: integer from 0 to 5000, initially 0
    - strength: Strength, initially Weak
    - note: optional text of at most 200 characters
";

/// A project of its own, removed at the end.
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
    fn new(name: &str) -> Clinic {
        let dir = std::env::temp_dir().join(format!("qed-owners-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("model")).unwrap();
        for f in ["owners.tuml", INFUSION, "model/drugs.tuml"] {
            std::fs::copy(format!("{ROOT}/model/fixtures/owners/{f}"), dir.join(f)).unwrap();
        }
        std::fs::write(dir.join("faster.tpatch"), PATCH).unwrap();
        Clinic(dir)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_qed"));
        c.args(args)
            .current_dir(&self.0)
            .env("QED_CHECK", gate().unwrap());
        c
    }

    /// The exit status, standard output and standard error.
    fn qed(&self, args: &[&str]) -> (i32, String, String) {
        let out = self.command(args).output().unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).unwrap();
    }
}

#[test]
fn the_story_of_a_change() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("story");
    let before = c.read(INFUSION);
    let (code, out, err) = c.qed(&["may", "."]);
    assert_eq!(code, 0, "{out}{err}");

    let may = ["may", INFUSION, "--patch", "faster.tpatch"];
    let (code, out, err) = c.qed(&may);
    assert_eq!(code, 4, "{out}{err}");
    assert!(
        out.contains("the area Dosing (TwoForDosing) needs 2 approvals"),
        "{out}"
    );

    // Applying is refused, and nothing is written.
    let (code, _, err) = c.qed(&["apply", INFUSION, "faster.tpatch"]);
    assert_eq!(code, 4, "{err}");
    assert!(
        err.contains("needs 2 approvals") && err.contains("is unchanged"),
        "{err}"
    );
    assert_eq!(c.read(INFUSION), before);
    let (code, out, _) = c.qed(&["apply", INFUSION, "faster.tpatch", "--format", "json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(code, 4);
    assert_eq!(
        (&v["applied"], &v["passes"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(v["decision"]["lacks"][0]["area"], "Dosing");
    assert_eq!(v["problems"][0]["rule"], "W.Approval");
    let several = [
        "apply",
        INFUSION,
        "faster.tpatch",
        "faster.tpatch",
        "--format",
        "json",
    ];
    let (code, out, _) = c.qed(&several);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (code, &v["passes"], &v["accepted"]),
        (4, &json!(false), &json!(false))
    );
    assert_eq!(c.read(INFUSION), before);
    // A trial says it too, and shows the model.
    let (code, out, err) = c.qed(&["apply", INFUSION, "faster.tpatch", "--dry-run"]);
    assert!(
        code == 0 && out.contains("0 to 400") && err.contains("needs 2"),
        "{err}"
    );

    // Proposed, approved by two, and applied.
    let on = |command: &str, by: &str| {
        c.qed(&[
            command,
            INFUSION,
            "--patch",
            "faster.tpatch",
            "--approvals",
            "faster.tuml",
            "--by",
            by,
            "--because",
            "Weak drugs may run faster",
        ])
    };
    let (code, _, err) = on("approve", "ada");
    assert!(code == 1 && err.contains("propose"), "{err}");
    assert_eq!(on("propose", "ben").0, 0);
    let (code, _, err) = on("approve", "ben");
    assert!(
        code == 1 && err.contains("nobody approves their own"),
        "{err}"
    );
    assert_eq!(on("approve", "ada").0, 0);
    let with = [
        "apply",
        INFUSION,
        "faster.tpatch",
        "--approvals",
        "faster.tuml",
    ];
    assert_eq!(c.qed(&with).0, 4);
    let (code, out, err) = on("approve", "carla");
    assert!(code == 0 && out.contains("accepted: "), "{out}{err}");

    // Edited after: the approvals are of another change.
    c.write("faster.tpatch", &PATCH.replace("400", "500"));
    let (code, _, err) = c.qed(&with);
    assert!(code == 4 && err.contains("before it was edited"), "{err}");
    let (code, _, err) = on("approve", "dora");
    assert!(code == 1 && err.contains("edited since"), "{err}");
    c.write("faster.tpatch", PATCH);
    let (code, _, err) = c.qed(&with);
    assert_eq!(code, 0, "{err}");
    assert!(c.read(INFUSION).contains("0 to 400"));
    // The gate holds for the record as for any model.
    let (code, out, err) = c.qed(&["check", "faster.tuml"]);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn a_project_may_be_warned_or_have_no_policy() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("warned");
    let policy = c.read("owners.tuml");
    c.write(
        "owners.tuml",
        &policy.replace("  - enforcement: Refuses\n", ""),
    );
    let before = c.read(INFUSION);
    let (code, _, err) = c.qed(&["apply", INFUSION, "faster.tpatch"]);
    assert!(code == 0 && err.contains("needs 2 approvals"), "{err}");
    assert!(c.read(INFUSION).contains("0 to 400"));

    // Without a policy, or with a model that only has its name, no word of
    // it anywhere.
    let bare = Clinic::new("bare");
    std::fs::remove_file(bare.0.join("owners.tuml")).unwrap();
    let runs = |c: &Clinic| {
        c.write(INFUSION, &before);
        [
            c.qed(&[
                "apply",
                INFUSION,
                "faster.tpatch",
                "--dry-run",
                "--format",
                "json",
            ]),
            c.qed(&["apply", INFUSION, "faster.tpatch", "--review", "page.md"]),
        ]
    };
    let without = runs(&bare);
    assert_eq!(without[1].0, 0);
    assert!(
        !without[0].1.contains("decision") && !without[1].2.contains("policy"),
        "{without:?}"
    );
    assert!(!bare.read("page.md").contains("Approvals"));
    bare.write(
        "owners.tuml",
        "Model Owners, version 1.\n\nA Owner has:\n  - name: text\n",
    );
    assert_eq!(runs(&bare), without);
}

#[test]
fn the_change_loop_ends_with_a_patch_that_waits() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("loop");
    let before = c.read(INFUSION);
    c.write(
        "wrong.tpatch",
        &PATCH.replace("400, initially 0", "400, initially 900"),
    );
    let run = |c: &Clinic| {
        c.qed(&[
            "change",
            INFUSION,
            "--request",
            "Allow faster infusions",
            "--patches",
            "wrong.tpatch",
            "faster.tpatch",
            "--transcript",
            "t.json",
            "--review",
            "page.md",
        ])
    };
    let (code, out, err) = run(&c);
    assert_eq!(code, 4, "{err}");
    assert!(
        out.starts_with("Patch for Infusion") && out.contains("0 to 400"),
        "{out}"
    );
    assert!(
        err.contains("awaits approval") && err.contains("from ada, ben or carla"),
        "{err}"
    );
    assert_eq!(c.read(INFUSION), before, "the model is unchanged");
    let t: Value = serde_json::from_str(&c.read("t.json")).unwrap();
    assert_eq!(t["accepted"], false);
    assert_eq!(t["rounds"][1]["outcome"], "awaiting");
    assert_eq!(t["decision"]["lacks"][0]["approvals"], 2);
    // What it printed is the change that is then approved.
    c.write("printed.tpatch", &out);
    let (code, _, _) = c.qed(&["may", INFUSION, "--patch", "printed.tpatch"]);
    assert_eq!(code, 4);

    // The policy under another spelling of its path is the policy.
    c.write(
        "loosen.tpatch",
        "Patch for Owners, version 1.\n\nRemove from TwoForDosing:\n  - approvals\n",
    );
    let whole = std::fs::canonicalize(c.0.join("owners.tuml")).unwrap();
    for path in [
        "owners.tuml",
        "./model/../owners.tuml",
        whole.to_str().unwrap(),
    ] {
        let (code, _, err) = c.qed(&["apply", path, "loosen.tpatch"]);
        assert!(
            code == 4 && err.contains("the policy itself"),
            "{path}: {err}"
        );
    }

    // A project may have it written, and it waits all the same.
    let policy = c.read("owners.tuml");
    c.write(
        "owners.tuml",
        &format!("{}  - writes unapproved: true\n", policy),
    );
    let (code, _, err) = run(&c);
    assert_eq!(code, 4, "{err}");
    assert!(c.read(INFUSION).contains("0 to 400"), "{err}");
}

#[test]
fn directories_and_reviews_are_judged_as_a_pull_request() {
    if gate().is_none() {
        return;
    }
    let (base, head) = (Clinic::new("base"), Clinic::new("head"));
    let text = head.read(INFUSION).replace("0 to 300", "0 to 400");
    head.write(INFUSION, &text);
    let at = "c".repeat(40);
    let review = |who: &str| json!({"user": {"login": who, "type": "User"}, "state": "APPROVED", "commit_id": at});
    head.write(
        "reviews.json",
        &json!([review("Ada"), review("Carla")]).to_string(),
    );
    let to = head.0.to_str().unwrap();
    let reviews = format!("{to}/reviews.json");
    let may = |by: &str, at: &str| {
        base.qed(&[
            "may",
            ".",
            to,
            "--by",
            by,
            "--reviews",
            &reviews,
            "--at",
            at,
            "--format",
            "json",
        ])
    };
    let (code, out, err) = may("ben", &at);
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("{out}{err}"));
    assert_eq!((code, &v["accepted"]), (0, &json!(true)), "{out}");
    assert_eq!(v["command"], "may");
    assert_eq!(may("ada", &at).0, 4, "her own change");
    assert_eq!(may("ben", &"d".repeat(40)).0, 4, "of a commit before");
    // A directory that is hidden where somebody works is not hidden here.
    std::fs::create_dir(head.0.join(".more")).unwrap();
    head.write(
        ".more/extra.tuml",
        "Model Extra, version 1.\n\nA Door has:\n  - open: boolean, initially false\n",
    );
    let (_, out, _) = base.qed(&["may", ".", to]);
    assert!(out.contains("add the model Extra"), "{out}");
    // A link to a policy is none: elsewhere it leads elsewhere.
    #[cfg(unix)]
    {
        let policy = head.0.join("owners.tuml");
        let text = head.read("owners.tuml");
        std::fs::remove_file(&policy).unwrap();
        std::os::unix::fs::symlink(base.0.join("owners.tuml"), &policy).unwrap();
        let (code, out, _) = base.qed(&["may", ".", to]);
        assert!(code == 4 && out.contains("remove the policy"), "{out}");
        std::fs::remove_file(&policy).unwrap();
        head.write("owners.tuml", &text);
    }
    // The policy that the change brings does not judge it.
    let policy = head.read("owners.tuml");
    head.write("owners.tuml", &policy.replace("  - approvals: 2\n", ""));
    let (code, out, _) = base.qed(&["may", ".", to, "--by", "ada"]);
    assert!(
        code == 4 && out.contains("needs 2 approvals") && out.contains("the policy itself"),
        "{out}"
    );
}

#[test]
fn an_agent_is_told_early_and_cannot_go_around() {
    if gate().is_none() {
        return;
    }
    let c = Clinic::new("agent");
    let before = c.read(INFUSION);
    let mut child = c
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let loosen = "Patch for Owners, version 1.\n\nRemove from TwoForDosing:\n  - approvals\n";
    let calls = [
        ("may", json!({"model": INFUSION, "patch": PATCH})),
        ("review", json!({"model": INFUSION, "patch": PATCH})),
        ("apply", json!({"model": INFUSION, "patch": PATCH})),
        ("apply_all", json!({"model": INFUSION, "patches": [PATCH]})),
        ("apply", json!({"model": "owners.tuml", "patch": loosen})),
    ];
    {
        let mut stdin = child.stdin.take().unwrap();
        for (id, (name, args)) in calls.iter().enumerate() {
            let m = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
            writeln!(stdin, "{m}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    let answers: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(answers.len(), calls.len());
    for (a, (name, _)) in answers.iter().zip(&calls) {
        let text = a["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("approval"), "{name}: {text}");
        assert_eq!(a["result"]["isError"], false, "{name}: {text}");
    }
    let last = answers[4]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(last.contains("the policy itself"), "{last}");
    assert_eq!(c.read(INFUSION), before);
    assert!(c.read("owners.tuml").contains("approvals: 2"));
}
