//! The gate checks all of a model or refuses it: a gate that meets a part it
//! does not know says so, and `qed` refuses a gate too old to do that. A
//! silent gate would let through what it never checked.

use std::path::Path;
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[test]
fn a_part_the_gate_does_not_know_is_refused() {
    let gate = format!("{ROOT}/lean/.lake/build/bin/qed-check");
    if !Path::new(&gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let ir = std::fs::read_to_string(format!("{ROOT}/model/fixtures/shop.ir.json")).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&ir).unwrap();
    // Deep inside, as a field added to attributes would be.
    json["classes"][0]["attrs"][0]["secrecy"] = "Secret".into();
    let dir = std::env::temp_dir().join(format!("qed-gate-versions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("newer.ir.json");
    std::fs::write(&file, json.to_string()).unwrap();
    let out = Command::new(&gate).arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("classes[].attrs[].secrecy"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The gate, the crates and the packages for Python and Node are of one
/// version.
#[test]
fn the_gate_tells_the_version_of_qed() {
    let gate = format!("{ROOT}/lean/.lake/build/bin/qed-check");
    if !Path::new(&gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let out = Command::new(&gate).arg("--version").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(said.trim(), format!("qed-check {version}"));
    for (package, said) in [
        ("python/Cargo.toml", format!("\nversion = \"{version}\"\n")),
        (
            "node/native/Cargo.toml",
            format!("\nversion = \"{version}\"\n"),
        ),
        (
            "node/package.json",
            format!("\n  \"version\": \"{version}\",\n"),
        ),
    ] {
        let text = std::fs::read_to_string(format!("{ROOT}/bindings/{package}")).unwrap();
        assert!(text.contains(&said), "{package}");
    }
}

/// A gate from before the check does not know the option that asks for it.
#[cfg(unix)]
#[test]
fn a_gate_that_would_pass_over_parts_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("qed-old-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("qed-check");
    std::fs::write(
        &old,
        "#!/bin/sh\n[ $# = 1 ] && { echo '[]'; exit 0; }\necho 'usage: qed-check IR.json' >&2\nexit 2\n",
    )
    .unwrap();
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["check", &format!("{ROOT}/model/domain/shop.tuml")])
        .env("QED_CHECK", &old)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("older than this qed"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}
