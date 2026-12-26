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

    // His patch says what it was written against: both changes are kept.
    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "ben.tpatch"]);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("both changes are kept"), "{said}");
    assert!(model().contains("1 to 500") && model().contains("at most 900"));

    // He changes the quantity too: a conflict.
    std::fs::write(dir.join("shop.tuml"), &after_ada).unwrap();
    std::fs::write(dir.join("ben.tpatch"), patch(50, 200)).unwrap();
    std::fs::write(dir.join("shop.tuml"), SHOP).unwrap();
    qed(
        &dir,
        &gate,
        &["apply", "shop.tuml", "ben.tpatch", "--record", "--dry-run"],
    );
    std::fs::write(dir.join("shop.tuml"), &after_ada).unwrap();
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
        (
            c["rule"].as_str(),
            c["element"].as_str(),
            c["property"].as_str()
        ),
        (Some("M.Property"), Some("Line.quantity"), Some("range"))
    );
    assert!(c["base"].as_str().unwrap().contains("to 99,"));
    assert!(c["theirs"].as_str().unwrap().contains("to 500,"));
    assert!(c["ours"].as_str().unwrap().contains("to 50,"));
    assert_eq!(v["problems"][0]["location"]["file"], "ben.tpatch");

    // Without a record, the model he had read says it as well.
    std::fs::write(dir.join("ben.tpatch"), patch(99, 900)).unwrap();
    let args = ["apply", "shop.tuml", "ben.tpatch", "--base", "read.tuml"];
    let (out, said) = qed(&dir, &gate, &args);
    assert!(out.status.success(), "{said}");
    assert!(model().contains("1 to 500") && model().contains("at most 900"));
    std::fs::write(dir.join("shop.tuml"), &after_ada).unwrap();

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

#[test]
fn several_patches_apply_together_and_a_bad_one_holds_up_no_other() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-several-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
    let head = "Patch for Shop, version 1.\n\nAdd:\n";
    let raise = patch(500, 200);
    let longer = patch(99, 900);
    let other = patch(50, 200);
    let class = format!("{head}  A Basket has:\n    - weight: integer from 0 to 9, initially 0\n");
    let needs = format!("{head}  Rule \"light\" for a Basket:\n    the weight is at most 9.\n");
    let bad = format!("{head}  A Line has:\n    - age: integer from 5 to 9, initially 0\n");
    write("shop.tuml", SHOP);
    for (n, t) in [
        ("needs", &needs),
        ("raise", &raise),
        ("bad", &bad),
        ("longer", &longer),
        ("other", &other),
        ("class", &class),
    ] {
        write(&format!("{n}.tpatch"), t);
    }
    let args = [
        "apply",
        "shop.tuml",
        "needs.tpatch",
        "raise.tpatch",
        "bad.tpatch",
        "longer.tpatch",
        "other.tpatch",
        "class.tpatch",
        "--json",
    ];
    let (out, said) = qed(&dir, &gate, &args);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let applied = [
        "raise.tpatch",
        "longer.tpatch",
        "class.tpatch",
        "needs.tpatch",
    ];
    assert_eq!(v["patches"], serde_json::json!(applied), "{v:#}");
    let held = v["held"].as_array().unwrap();
    assert_eq!(held.len(), 2, "{v:#}");
    assert_eq!(
        (&held[0]["patch"], &held[0]["with"]),
        (&"bad.tpatch".into(), &serde_json::json!([]))
    );
    assert_eq!(held[0]["problems"][0]["rule"], "R.InitialRange");
    assert_eq!(
        (&held[1]["patch"], &held[1]["with"]),
        (&"other.tpatch".into(), &serde_json::json!(["raise.tpatch"]))
    );
    assert_eq!(held[1]["conflicts"][0]["element"], "Line.quantity");
    let model = std::fs::read_to_string(dir.join("shop.tuml")).unwrap();
    assert!(
        model.contains("1 to 500") && model.contains("900") && model.contains("light"),
        "{model}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_patch_is_written_for_the_model_of_today() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-rebase-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
    write("read.tuml", SHOP);
    let today = SHOP
        .replace("to 99,", "to 500,")
        .replace("A Line has", "A Row has");
    write("shop.tuml", &today);
    write("p.tpatch", &patch(99, 900));
    let (out, said) = qed(&dir, &gate, &["rebase", "shop.tuml", "p.tpatch"]);
    assert!(!out.status.success() && said.contains("--base"), "{said}");
    let args = [
        "rebase",
        "shop.tuml",
        "p.tpatch",
        "--base",
        "read.tuml",
        "--out",
        "q.tpatch",
    ];
    let (out, said) = qed(&dir, &gate, &args);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("Line is renamed to Row"), "{said}");
    let q = std::fs::read_to_string(dir.join("q.tpatch")).unwrap();
    assert!(
        q.contains("Replace:\n  A Row has:") && q.contains("Written against:\n  A Row has:"),
        "{q}"
    );
    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "q.tpatch"]);
    assert!(out.status.success(), "{said}");
    let model = std::fs::read_to_string(dir.join("shop.tuml")).unwrap();
    assert!(
        model.contains("1 to 500") && model.contains("900"),
        "{model}"
    );
    // Nothing between: the author's own words, with the record.
    write("shop.tuml", SHOP);
    let args = ["rebase", "shop.tuml", "p.tpatch", "--base", "read.tuml"];
    let (out, _) = qed(&dir, &gate, &args);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(patch(99, 900).trim_end()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The premises of a patch (step 61c): a rule written for a range that has
/// changed since applies, and is pointed out.
#[test]
fn a_premise_changed_since_is_pointed_out() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-premise-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rule = "Patch for Shop, version 1.\n\nAdd:\n  Rule \"some\" for a Line:\n    the quantity is at least 1.\n";
    std::fs::write(dir.join("shop.tuml"), SHOP).unwrap();
    std::fs::write(dir.join("p.tpatch"), rule).unwrap();
    qed(
        &dir,
        &gate,
        &["apply", "shop.tuml", "p.tpatch", "--record", "--dry-run"],
    );
    std::fs::write(dir.join("shop.tuml"), SHOP.replace("to 99,", "to 500,")).unwrap();
    let (out, said) = qed(&dir, &gate, &["apply", "shop.tuml", "p.tpatch"]);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("warning[M.Surprising] Line.quantity"),
        "{said}"
    );
    let model = std::fs::read_to_string(dir.join("shop.tuml")).unwrap();
    assert!(
        model.contains("1 to 500") && model.contains("Rule \"some\""),
        "{model}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
