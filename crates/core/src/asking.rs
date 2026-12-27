//! `qed ask`: a question about a model, answered by `qed_ask` with the gate
//! as its evaluator, on texts held in memory (step 55).

use qed_ask::{Answered, Refused, Subject};
use qed_model::ir::Model;
use serde_json::json;

use crate::contract::Run;
use crate::gate::{Question, Tools, canonical_text};
use crate::{Error, Result, Workspace, limits};

pub use qed_ask::{LIMIT, forms, goes_on};

/// What came of a question.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The contract's object: `question`, `corrections` and `answer`.
    pub run: Run,
    pub outcome: std::result::Result<Answered, Refused>,
}

impl Asked {
    /// The answer as its grammar writes it; or why there is none, with the
    /// nearest forms.
    pub fn text(&self) -> Result<String> {
        match &self.outcome {
            Ok(a) => qed_ask::text(&a.answer).map_err(Error::Fault),
            Err(r) => Ok(refusal(r)),
        }
    }

    /// Why it is not answered, as problems of the contract.
    pub fn problems(&self) -> serde_json::Value {
        match &self.outcome {
            Ok(_) => json!([]),
            Err(r) => json!([problem(r)]),
        }
    }

    /// The contract's object, as printed.
    pub fn json(&self) -> String {
        self.run.render(self.problems())
    }
}

/// The model of that name with the models it uses, and their texts.
fn subject(ws: &Workspace, file: &str) -> Result<Subject> {
    let text = ws.text(file)?;
    let used = ws.used(file, &text)?;
    let beside = match used.is_empty() {
        true => Default::default(),
        false => ws.models_beside(file),
    };
    let used = used
        .into_iter()
        .map(|m| {
            let text = beside.text(&m.name).map(str::to_string);
            (m, text)
        })
        .collect();
    Subject::new(&text, used).map_err(|e| Error::unread_at(file, &e))
}

/// Answers a question about the model in `file`, listing at most `limit`
/// findings.
pub fn ask(
    ws: &Workspace,
    file: &str,
    question: &str,
    limit: usize,
    tools: &Tools<'_>,
) -> Result<Asked> {
    let subject = subject(ws, file)?;
    // What the evaluator cannot do is the gate's failure, not the
    // question's: kept, and given instead of the words it becomes.
    let failed = std::cell::RefCell::new(None);
    let evaluate = |m: &Model| -> std::result::Result<Vec<qed_ask::Evaluation>, String> {
        let asked = limits::growth(m)
            .and_then(|()| canonical_text(m))
            .and_then(|json| tools.ask(Question::Evaluate, &json))
            .and_then(|found| {
                found
                    .ok_or_else(|| Error::Gate("no gate is there to evaluate the condition".into()))
            });
        asked.map_err(|e| {
            let said = e.to_string();
            *failed.borrow_mut() = Some(e);
            said
        })
    };
    let outcome = qed_ask::ask(&subject, question, limit, &evaluate);
    if let Err(r) = &outcome
        && !r.fault
    {
        return Err(failed
            .into_inner()
            .unwrap_or_else(|| Error::Fault(r.error.message.clone())));
    }
    let mut run = Run::new("ask", file);
    match &outcome {
        Ok(a) => {
            run.set("question", json!(a.question));
            run.set("corrections", json!(a.corrections));
            run.set("answer", json!(a.answer));
        }
        Err(r) => run.set("question", json!(r.question)),
    }
    Ok(Asked { run, outcome })
}

/// Why a question is not answered: the question, where it goes wrong, and
/// the nearest forms.
fn refusal(r: &Refused) -> String {
    let mut out = format!("error: {}\n", r.error.message);
    if !r.question.is_empty() {
        let before = " ".repeat(r.error.pos.column.saturating_sub(1) as usize);
        out += &format!("  {}\n  {before}^\n", r.question);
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
        "message": r.error.message,
        "hint": (!r.forms.is_empty()).then(|| format!("ask, for example: {}", r.forms.join(" "))),
        "location": {"file": "question", "line": r.error.pos.line, "column": r.error.pos.column},
    })
}
