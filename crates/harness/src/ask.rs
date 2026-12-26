//! `qed ask MODEL "QUESTION"` (step 55): a question about a model, answered
//! by `qed_ask` with the Lean gate as its evaluator. Here: the files, the
//! gate and the two forms of the answer, text and the JSON contract.

use qed_ask::{Refused, Subject};
use qed_model::tuml::workspace;
use serde_json::json;

use crate::reference::run_checker_as;
use crate::{Rejected, Result, canonical, contract, used_of};

/// The model in `file` with the models it uses, and their texts.
fn subject(file: &str) -> Result<Subject> {
    let text = std::fs::read_to_string(file)?;
    let used = used_of(file)?;
    let dir = std::path::Path::new(file)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let files = if used.is_empty() {
        Default::default()
    } else {
        workspace::models_in(dir).models
    };
    let used = used
        .into_iter()
        .map(|m| {
            let text = files
                .get(&m.name)
                .and_then(|p| std::fs::read_to_string(p).ok());
            (m, text)
        })
        .collect();
    Ok(Subject::new(&text, used).map_err(|e| format!("{file}: {e}"))?)
}

pub fn run(file: &str, rest: &[&str]) -> Result<()> {
    let (mut question, mut json, mut complete) = (None, false, false);
    let mut limit = qed_ask::LIMIT;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--format" => match it.next() {
                Some(&"json") => json = true,
                Some(&"text") => json = false,
                _ => return Err("--format needs text or json".into()),
            },
            "--limit" => {
                limit = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--limit needs a whole number")?;
            }
            "--complete" => complete = true,
            a if question.is_none() && !a.starts_with("--") => question = Some(a),
            other => return Err(format!("qed ask: unexpected argument {other:?}").into()),
        }
    }
    let Some(question) = question else {
        // Without a question: the forms one may have.
        for f in qed_ask::forms() {
            println!("{f}");
        }
        return Ok(());
    };
    if complete {
        for w in qed_ask::goes_on(question) {
            println!("{w}");
        }
        return Ok(());
    }
    let subject = subject(file)?;
    let evaluate = |m: &qed_model::ir::Model| {
        canonical::to_string(m)
            .map_err(|e| e.to_string())
            .and_then(|j| {
                run_checker_as::<Vec<qed_ask::Evaluation>>(&["--evaluate"], &j)
                    .map_err(|e| e.to_string())
            })
    };
    let answered = qed_ask::ask(&subject, question, limit, &evaluate);
    if json {
        contract::start("ask", file);
    }
    match answered {
        Ok(a) if json => {
            contract::set("question", json!(a.question));
            contract::set("corrections", json!(a.corrections));
            contract::set("answer", serde_json::to_value(&a.answer)?);
            print!("{}", contract::render(json!([])));
            Ok(())
        }
        Ok(a) => {
            print!("{}", qed_ask::text(&a.answer)?);
            Ok(())
        }
        Err(r) if !r.fault => Err(r.error.message.into()),
        Err(r) if json => {
            contract::set("question", json!(r.question));
            print!("{}", contract::render(json!([problem(&r)])));
            Err(Rejected.into())
        }
        Err(r) => {
            eprint!("{}", refusal(&r));
            Err(Rejected.into())
        }
    }
}

/// Why a question is not answered: the question, where it goes wrong, and
/// the nearest forms.
fn refusal(r: &Refused) -> String {
    let mut out = format!("error: {}\n", r.error.message);
    if !r.question.is_empty() {
        let before: usize = r.error.pos.column.saturating_sub(1) as usize;
        out += &format!("  {}\n  {}^\n", r.question, " ".repeat(before));
    }
    if !r.forms.is_empty() {
        out += "ask, for example:\n";
        for f in &r.forms {
            out += &format!("  {f}\n");
        }
    }
    out
}

fn problem(r: &Refused) -> serde_json::Value {
    json!({
        "rule": "Read",
        "severity": "error",
        "message": r.error.message,
        "hint": (!r.forms.is_empty()).then(|| format!("ask, for example: {}", r.forms.join(" "))),
        "location": {"file": "question", "line": r.error.pos.line, "column": r.error.pos.column},
        "fixes": [],
    })
}
