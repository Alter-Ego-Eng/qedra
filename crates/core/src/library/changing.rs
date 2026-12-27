//! The operations of the library on more than one change, and on questions:
//! what changes, several patches, a patch for the model of today, an answer.

use qed_model::clock;

use super::{
    AppliedAll, Asked, Compared, Failure, Held, Library, Metamodel, PATCH, Rebased, Verdict,
    document, judged, or_fault, problems, refused,
};
use crate::comparing::{self, After};
use crate::contract::{self, Run};
use crate::{Error, asking, several};

/// A place among the patches.
fn place(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl Library {
    /// What changes from the text called `file` to the state `after` asks
    /// for.
    pub(super) fn compared(
        &self,
        file: &str,
        given: (&'static str, &str),
        after: impl for<'a> FnOnce(&'a str) -> After<'a> + Send + 'static,
    ) -> Result<Compared, Failure> {
        let (name, text) = (file.to_string(), given.1.to_string());
        let none = |problems, json| Compared {
            reads: false,
            problems,
            changes: Vec::new(),
            reworded: Vec::new(),
            corrections: Vec::new(),
            page: None,
            json,
        };
        let done = self.read(&[given], move |ws, tools| {
            let states = match comparing::states(ws, &name, after(&text), tools)? {
                Ok(states) => states,
                Err(found) => {
                    let run = Run::new("diff", &name);
                    let json = contract::text(&found.result(&run, tools.lexicon));
                    return Ok(none(judged(&found, tools)?.problems, json));
                }
            };
            clock::look();
            let c = states.compare()?;
            clock::look();
            let extra = comparing::Extra::default();
            Ok(Compared {
                reads: true,
                problems: Vec::new(),
                changes: c.changes()?,
                reworded: states.reworded.clone(),
                corrections: states.corrections.clone(),
                page: Some(c.page(&extra)?),
                json: c.json(&extra),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("diff", file), problems))?;
                Ok(none(problems, json))
            }
            done => or_fault(done),
        }
    }

    pub(super) fn asked(&self, file: &str, question: &str, limit: i64) -> Result<Asked, Failure> {
        let (name, text) = (file.to_string(), question.to_string());
        let limit = match usize::try_from(limit) {
            Ok(0) => asking::LIMIT,
            Ok(n) => n,
            Err(_) => return Err(super::misuse(format!("limit is {limit}, below 0"))),
        };
        let done = self.read(&[], move |ws, tools| {
            let a = asking::ask(ws, &name, &text, limit, tools)?;
            let (question, corrections, answer) = match &a.outcome {
                Ok(o) => {
                    let answer = document(Metamodel::Answer, &o.answer)?;
                    (o.question.clone(), o.corrections.clone(), Some(answer))
                }
                Err(r) => (r.question.clone(), Vec::new(), None),
            };
            Ok(Asked {
                answered: answer.is_some(),
                question: Some(question).filter(|q| !q.is_empty()),
                corrections,
                problems: problems(contract::normalised(a.problems()))?,
                text: match answer.is_some() {
                    true => Some(a.text()?),
                    false => None,
                },
                answer,
                json: a.json(),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("ask", file), problems))?;
                Ok(Asked {
                    answered: false,
                    question: None,
                    corrections: Vec::new(),
                    problems,
                    answer: None,
                    text: None,
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    pub(super) fn applied_all(
        &self,
        file: &str,
        patches: &[String],
        fix: bool,
    ) -> Result<AppliedAll, Failure> {
        let name = file.to_string();
        // Each by its place, from 1, as people count.
        let named: Vec<(String, String)> = patches
            .iter()
            .enumerate()
            .map(|(i, p)| (format!("{PATCH}-{}", i + 1), p.clone()))
            .collect();
        let given: Vec<(&'static str, &str)> =
            patches.iter().map(|p| (PATCH, p.as_str())).collect();
        let done = self.read(&given, move |ws, tools| {
            let s = several::apply_several(ws, &name, &named, fix, tools)?;
            let j = judged(&s.found, tools)?;
            let held = |h: &several::Held| {
                Ok(Held {
                    patch: place(h.patch),
                    together: h.with.iter().copied().map(place).collect(),
                    problems: judged(&h.found, tools)?.problems,
                    conflicts: h.conflicts.clone(),
                })
            };
            Ok(AppliedAll {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                text: Some(s.text.clone()),
                model: match &s.model {
                    Some(m) => Some(document(Metamodel::Qed, m)?),
                    None => None,
                },
                applied: s.applied.iter().copied().map(place).collect(),
                held: s.held.iter().map(held).collect::<crate::Result<_>>()?,
                json: s.json(false, tools),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("apply", file), problems))?;
                Ok(AppliedAll {
                    verdict: Verdict::Fails,
                    gate: None,
                    problems,
                    text: None,
                    model: None,
                    applied: Vec::new(),
                    held: Vec::new(),
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    pub(super) fn rebased(&self, file: &str, patch: &str, base: &str) -> Result<Rebased, Failure> {
        let (name, text) = (file.to_string(), patch.to_string());
        let read = Some(base.to_string()).filter(|b| !b.is_empty());
        let given = [(PATCH, patch), ("base", base)];
        let done = self.read(&given, move |ws, tools| {
            let done = several::rebase(ws, &name, (PATCH, &text), read, tools)?;
            let found = match &done {
                Ok(r) => &r.found,
                Err(refused) => &refused.found,
            };
            let j = judged(found, tools)?;
            let (patch, kept, notes, conflicts) = match done {
                Ok(r) => (Some(r.patch), r.kept, r.notes, Vec::new()),
                Err(refused) => (None, false, Vec::new(), refused.conflicts),
            };
            Ok(Rebased {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                patch,
                kept,
                notes,
                conflicts,
            })
        })?;
        match done {
            Err(Error::Refused { problems: p, .. }) => Ok(Rebased {
                verdict: Verdict::Fails,
                gate: None,
                problems: or_fault(problems(p))?,
                patch: None,
                kept: false,
                notes: Vec::new(),
                conflicts: Vec::new(),
            }),
            done => or_fault(done),
        }
    }
}
