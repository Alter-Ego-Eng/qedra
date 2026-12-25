//! The generated package is in `ruff format` layout at the profile's line
//! length (`[firestore] line_length`, 88 by default): checked with ruff
//! when it is installed, as in CI.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_python_firestore::PythonFirestore;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

/// The shipped profile, with a role reading every class (a long set) and
/// the line length given.
fn generate(line_length: Option<usize>) -> Emitter {
    let mut text = std::fs::read_to_string(root().join("profiles/firestore.toml")).unwrap();
    if let Some(n) = line_length {
        text = text.replace("line_length = 88\n", &format!("line_length = {n}\n"));
    }
    text.push_str(
        "\n[firestore.roles.auditor]\nread = [\"Telescope\", \"Campaign\", \"Exposure\", \"Instrument\", \"Note\"]\n",
    );
    let profile = qed_mda::Profile::parse(&text).unwrap();
    let model = std::fs::read_to_string(root().join("model/fixtures/observatory.tuml")).unwrap();
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(&model).unwrap());
    let mut out = Emitter::default();
    PythonFirestore
        .generate(
            &Input {
                used: &[],
                model: &model,
                profile: "firestore",
                platform: None,
                cartridges: &["python-firestore".to_string()],
                settings: Some(&profile),
            },
            &mut out,
        )
        .unwrap();
    out
}

fn ruff() -> bool {
    Command::new("ruff")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn written(out: &Emitter, name: &str) -> PathBuf {
    // Its own folder: tests run at the same time, at the same widths.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qed-firestore-layout-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in out.files() {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    dir
}

fn assert_ruff_layout(out: &Emitter, width: usize) {
    if !ruff() {
        return;
    }
    let dir = written(out, &width.to_string());
    // With magic trailing commas kept (ruff's default) and ignored: the
    // layout is ruff's own either way.
    for skip in ["false", "true"] {
        let r = Command::new("ruff")
            .args(["format", "--isolated", "--no-cache", "--diff"])
            .arg(format!("--line-length={width}"))
            .arg(format!("--config=format.skip-magic-trailing-comma={skip}"))
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "not in ruff's layout at {width} columns:\n{}",
            String::from_utf8_lossy(&r.stdout)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_default_layout_is_ruffs_at_88_columns() {
    let out = generate(None);
    let access = &out.files()["observatory_firestore/access.py"];
    // A pair of sets too long for its line: one set per line.
    assert!(
        access.contains("    \"auditor\": (\n        frozenset({\"Campaign\", "),
        "{access}"
    );
    assert!(!out.files()["pyproject.toml"].contains("[tool.ruff]\n"));
    // The profile's context module imports as first party (ruff I001).
    assert!(
        out.files()["pyproject.toml"]
            .ends_with("\n[tool.ruff.lint.isort]\nknown-first-party = [\"observatory_tenancy\"]\n")
    );
    assert_ruff_layout(&out, 88);
}

#[test]
fn the_profile_sets_the_line_length() {
    let out = generate(Some(100));
    assert!(
        out.files()["pyproject.toml"].contains("\n[tool.ruff]\nline-length = 100\n"),
        "{}",
        out.files()["pyproject.toml"]
    );
    assert_ruff_layout(&out, 100);
    assert_ruff_layout(&generate(Some(120)), 120);
    // The fixed parts' functions are laid out again.
    let store = &out.files()["observatory_firestore/store.py"];
    assert!(store.contains("    def create_document(self, shape: Shape, cls: type[T], parent: str | None, value: T) -> Read[T]:\n"), "{store}");
    let contract = &out.files()["observatory_firestore/contract.py"];
    assert!(contract.contains("def check_key(key: Any, what: str, pattern: str | None = None, format: str | None = None) -> str:\n"), "{contract}");
    assert_ne!(out.files(), generate(None).files());
}

/// The checks of who may do what, as wide as the profile says.
#[test]
fn a_store_with_rights_is_laid_out_at_every_width() {
    let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap();
    let toml = read("model/fixtures/workspaces.firestore.toml");
    let model = qed_model::tuml::parse(&read("model/fixtures/workspaces.tuml")).unwrap();
    let model = qed_model::lowering::lower(&model);
    for width in [88, 100, 120] {
        let text = toml.replace("line_length = 88", &format!("line_length = {width}"));
        let profile = qed_mda::Profile::parse(&text).unwrap();
        let mut out = Emitter::default();
        PythonFirestore
            .generate(
                &Input {
                    used: &[],
                    model: &model,
                    profile: "firestore",
                    platform: None,
                    cartridges: &["python-firestore".to_string()],
                    settings: Some(&profile),
                },
                &mut out,
            )
            .unwrap();
        assert_ruff_layout(&out, width);
    }
}
