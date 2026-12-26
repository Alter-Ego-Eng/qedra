//! Two patches written against one model, each a `Replace:` of the same
//! class: the second never undoes the first silently (step 61a).

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const SHOP: &str = "Model Shop, version 1.

A Line has:
  - quantity: integer from 1 to 99, initially 1
  - note: text of at most 200 characters
";

fn patch(quantity: u32, note: u32) -> String {
    format!(
        "Patch for Shop, version 1.\n\nReplace:\n  A Line has:\n    - quantity: integer from 1 to {quantity}, initially 1\n    - note: text of at most {note} characters\n"
    )
}

fn gate() -> Option<String> {
    let g = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lean/.lake/build/bin/qed-check"
    );
    std::path::Path::new(g).exists().then(|| g.to_string())
}

fn qed(dir: &Path, gate: &str, args: &[&str]) -> (Output, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(dir)
        .env("QED_CHECK", gate)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out, said)
}

#[test]
fn the_second_patch_does_not_undo_the_first() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-lost-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("shop.tuml", SHOP.to_string()),
        ("read.tuml", SHOP.to_string()),
        ("ada.tpatch", patch(500, 200)),
        ("ben.tpatch", patch(99, 900)),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let model = || std::fs::read_to_string(dir.join("shop.tuml")).unwrap();

    // Ben records what he had read, without applying.
    let args = ["apply", "shop.tuml", "ben.tpatch", "--record", "--dry-run"];
    let (out, said) = qed(&dir, &gate, &args);
    assert!(out.status.success(), "{said}");
    let recorded = std::fs::read_to_string(dir.join("ben.tpatch")).unwrap();
    assert!(recorded.contains("Written against:"), "{recorded}");

    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "ada.tpatch"]);
    assert!(out.status.success() && !said.contains("M."), "{said}");
    let after_ada = model();
    assert!(after_ada.contains("1 to 500"));

    // His patch says what it was written against: a conflict.
    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "ben.tpatch"]);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("M.Property") && said.contains("as it was read"),
        "{said}"
    );
    assert_eq!(model(), after_ada);

    let args = ["apply", "shop.tuml", "ben.tpatch", "--format", "json"];
    let (out, _) = qed(&dir, &gate, &args);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&v["passes"], &v["applied"]),
        (&false.into(), &false.into())
    );
    let c = &v["conflicts"][0];
    assert_eq!(
        (c["rule"].as_str(), c["element"].as_str()),
        (Some("M.Property"), Some("Line"))
    );
    assert!(c["base"].as_str().unwrap().contains("to 99,"));
    assert!(c["theirs"].as_str().unwrap().contains("to 500,"));
    assert!(c["ours"].as_str().unwrap().contains("900"));

    // Without a record, the model he had read says it as well.
    std::fs::write(dir.join("ben.tpatch"), patch(99, 900)).unwrap();
    let args = ["apply", "shop.tuml", "ben.tpatch", "--base", "read.tuml"];
    let (out, said) = qed(&dir, &gate, &args);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(model(), after_ada);

    // With neither, qed cannot know: it applies, and says what it does.
    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "ben.tpatch"]);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("warning[M.Unrecorded] Line"), "{said}");
    assert!(
        said.contains("\"500,\" becomes \"99,\"") || said.contains("500"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
