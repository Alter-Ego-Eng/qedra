//! `qed change` while others work: the model changed between the request
//! and the answer keeps both changes or is left as it is; what the source
//! is told from round to round; a dry run; wrong uses.

use std::path::PathBuf;
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 9, initially 0
  - colour: text of at most 9 characters
";

/// A level up to 7.
const PATCH: &str = "Patch for Lamp, version 1.

Replace:
  A Lamp has:
    - level: integer from 0 to 7, initially 0
    - colour: text of at most 9 characters
";

fn gate() -> Option<String> {
    let g = std::env::var("QED_CHECK")
        .unwrap_or_else(|_| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    std::path::Path::new(&g).exists().then_some(g)
}

struct Project {
    dir: PathBuf,
    gate: String,
}

impl Project {
    fn new(name: &str) -> Option<Project> {
        let Some(gate) = gate() else {
            eprintln!("skipped: the Lean gate is not built");
            return None;
        };
        let dir = std::env::temp_dir().join(format!("qed-change-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = Project { dir, gate };
        p.write("lamp.tuml", LAMP);
        Some(p)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap()
    }

    /// `qed change lamp.tuml` with these arguments: whether it passed, its
    /// output and what it says.
    fn change(&self, args: &[&str]) -> (bool, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_qed"))
            .args(["change", "lamp.tuml"])
            .args(args)
            .current_dir(&self.dir)
            .env("QED_CHECK", &self.gate)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }
}

/// Somebody adds an attribute while the source is asked: both stay.
#[test]
fn a_change_made_meanwhile_is_kept() {
    let Some(p) = Project::new("meanwhile") else {
        return;
    };
    p.write("answer.tpatch", PATCH);
    p.write(
        "theirs.tuml",
        &format!("{LAMP}\nA Shade has:\n  - width: integer from 0 to 50, initially 0\n"),
    );
    let (passed, out, err) = p.change(&[
        "--request",
        "at most 7",
        "--command",
        "cp theirs.tuml lamp.tuml; cat answer.tpatch",
    ]);
    assert!(passed, "{out}{err}");
    assert!(
        err.contains("with what others have changed since the first round"),
        "{err}"
    );
    let model = p.read("lamp.tuml");
    assert!(
        model.contains("0 to 7,") && model.contains("A Shade has:"),
        "{model}"
    );
}

/// Somebody changes the same: theirs is not overwritten.
#[test]
fn a_change_of_the_same_made_meanwhile_is_not_undone() {
    let Some(p) = Project::new("same") else {
        return;
    };
    p.write("answer.tpatch", PATCH);
    let theirs = LAMP.replace("0 to 9,", "0 to 5,");
    p.write("theirs.tuml", &theirs);
    let (passed, out, err) = p.change(&[
        "--request",
        "at most 7",
        "--command",
        "cp theirs.tuml lamp.tuml; cat answer.tpatch",
    ]);
    assert!(!passed, "{out}{err}");
    assert!(err.contains("it is unchanged"), "{err}");
    assert_eq!(p.read("lamp.tuml"), theirs);
}

/// The second round is told what was wrong with the first, and the model is
/// written once, or never by a dry run.
#[test]
fn a_round_is_told_what_was_wrong_with_the_one_before() {
    let Some(p) = Project::new("rounds") else {
        return;
    };
    p.write("1.tpatch", &PATCH.replace("initially 0", "initially 8"));
    p.write("2.tpatch", PATCH);
    p.write("request.txt", "at most 7\n");
    let args = [
        "--request-file",
        "request.txt",
        "--patches",
        "1.tpatch",
        "2.tpatch",
        "--transcript",
        "t.json",
        "--dry-run",
    ];
    let (passed, out, err) = p.change(&args);
    assert!(passed, "{out}{err}");
    assert!(out.contains("0 to 7,"), "{out}");
    assert_eq!(p.read("lamp.tuml"), LAMP, "a dry run writes nothing");
    let t: serde_json::Value = serde_json::from_str(&p.read("t.json")).unwrap();
    assert_eq!(t["change"], "at most 7");
    assert_eq!(t["accepted"], true);
    assert_eq!(t["rounds"][0]["outcome"], "rejected", "{t:#}");
    assert!(
        t["rounds"][0]["feedback"].as_str().unwrap().contains('8'),
        "{t:#}"
    );
    assert_eq!(t["rounds"][1]["outcome"], "accepted");
    assert_eq!(t["rounds"][1]["feedback"], "");
    // One round is not enough.
    let (passed, _, _) = p.change(&[&args[..], &["--rounds", "1"]].concat());
    assert!(!passed);
    assert_eq!(p.read("lamp.tuml"), LAMP);
}

#[test]
fn a_wrong_use_of_the_loop_is_told() {
    let Some(p) = Project::new("uses") else {
        return;
    };
    for (args, said) in [
        (
            &["--request", "x"][..],
            "give exactly one source: --patches, --command or --claude",
        ),
        (
            &["--request", "x", "--patches", "a", "--command", "b"],
            "give exactly one source",
        ),
        (
            &["--command", "cat"],
            "give the change: --request or --request-file",
        ),
        (&["--request"], "--request needs a value"),
        (&["--rounds", "21"], "--rounds needs a number from 1 to 20"),
        (&["--round", "2"], "unexpected argument \"--round\""),
    ] {
        let (passed, _, err) = p.change(args);
        assert!(!passed && err.contains(said), "{args:?}: {err}");
    }
    assert_eq!(p.read("lamp.tuml"), LAMP);
}
