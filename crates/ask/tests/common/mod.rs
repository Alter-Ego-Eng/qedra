//! Models and the gate, for the tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use qed_ask::{Answered, Evaluation, Subject};
use qed_model::ir::Model;
use qed_model::tuml::workspace;

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The Lean gate, if it is built.
pub fn gate() -> Option<PathBuf> {
    let g = repository().join("lean/.lake/build/bin/qed-check");
    g.exists().then_some(g)
}

/// The gate's evaluator (`qed-check --evaluate`).
pub fn evaluate(model: &Model) -> Result<Vec<Evaluation>, String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let gate = gate().ok_or("the Lean gate is not built")?;
    let file = std::env::temp_dir().join(format!(
        "qed-ask-{}-{}.json",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let json = qed_model::canonical::to_string(model).map_err(|e| e.to_string())?;
    std::fs::write(&file, json).map_err(|e| e.to_string())?;
    let out = Command::new(gate)
        .args(["--known", "--evaluate"])
        .arg(&file)
        .output()
        .map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&file);
    let out = out?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// A model of the repository with the models it uses and their texts.
pub fn subject(file: &str) -> Subject {
    let path = repository().join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let files = workspace::models_in(path.parent().unwrap()).models;
    let used = workspace::used_models(&path)
        .unwrap()
        .into_iter()
        .map(|m| {
            let t = files
                .get(&m.name)
                .map(|p| std::fs::read_to_string(p).unwrap());
            (m, t)
        })
        .collect();
    Subject::new(&text, used).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The answer as `qed ask` prints it, or why the question is refused.
pub fn ask(s: &Subject, question: &str) -> (String, Option<Answered>) {
    match qed_ask::ask(s, question, qed_ask::LIMIT, &evaluate) {
        Ok(a) => (qed_ask::text(&a.answer).unwrap(), Some(a)),
        Err(r) => (
            format!("refused: {}\n{}\n", r.error.message, r.forms.join("\n")),
            None,
        ),
    }
}
