//! Several patches at once, and a patch written for an earlier model (roadmap
//! step 61c). Patches written against one model are merged one with the
//! other; the gate runs once when all hold, and one bad patch does not hold
//! up the others.

use qed_model::ir::Model;
use qed_model::library::Conflict;
use qed_model::merging::{Takes, as_patch};
use qed_model::tuml::{self, original};
use serde_json::{Value, json};

use crate::applying::{self, Notes, Options};
use crate::contract::Run;
use crate::found::Found;
use crate::gate::Tools;
use crate::merging::{self, smallest};
use crate::report::Format;
use crate::{Error, Result, Workspace};

/// A patch that was not applied, and why.
#[derive(Debug, Clone)]
pub struct Held {
    /// Its place among the patches given.
    pub patch: usize,
    /// The patches it cannot be held with: none when it fails alone.
    pub with: Vec<usize>,
    pub found: Found,
    pub conflicts: Vec<Conflict>,
}

/// What `apply_several` gives.
#[derive(Debug, Clone)]
pub struct Several {
    pub run: Run,
    /// The model with every patch that holds.
    pub text: String,
    pub model: Option<Model>,
    /// The patches applied, by place; each after those it needs.
    pub applied: Vec<usize>,
    pub held: Vec<Held>,
    /// What the gate says of the result.
    pub found: Found,
}

impl Several {
    /// The contract's object; `written` says whether the model was.
    pub fn json(&self, written: bool, tools: &Tools<'_>) -> String {
        let mut run = self.run.clone();
        run.set("applied", json!(written));
        if !written && self.found.no_error() {
            run.set("text", json!(self.text));
        }
        self.found.render(Format::Json, &run, tools.lexicon)
    }
}

/// Apply patches written against the text of `file`, or that say what they
/// were written against. Where two cannot be held together, the one given
/// first is applied.
pub fn apply_several(
    ws: &Workspace,
    file: &str,
    patches: &[(String, String)],
    fix: bool,
    tools: &Tools<'_>,
) -> Result<Several> {
    let base = ws.text(file)?;
    // Each patch without the gate: what it makes of the model alone.
    let quiet = Tools {
        gate: None,
        ..*tools
    };
    let on = |text: &str, i: usize, tools: &Tools<'_>| {
        let there = ws.with(file, text);
        let (name, patch) = &patches[i];
        let options = Options {
            fix,
            ..Options::default()
        };
        let notes = &mut Notes::default();
        applying::apply(&there, file, (name, patch), options, tools, notes)
    };
    let text_on = |text: &str, i: usize| -> Option<String> {
        let done = on(text, i, &quiet).ok()?;
        done.texts.first().map(|(_, t)| t.clone())
    };
    let made: Vec<Option<String>> = (0..patches.len()).map(|i| text_on(&base, i)).collect();
    // One with the other, in the order given.
    let join = |set: &[usize]| -> std::result::Result<String, (usize, Vec<Conflict>)> {
        let mut now = base.clone();
        for &i in set {
            now = match &made[i] {
                Some(mine) => {
                    let m = merging::merge(ws, file, [&base, &now, mine], &Takes::new(), &quiet)
                        .map_err(|_| (i, Vec::new()))?;
                    if m.model.is_none() {
                        return Err((i, m.conflicts));
                    }
                    m.text
                }
                // It needs what another adds.
                None => text_on(&now, i).ok_or((i, Vec::new()))?,
            };
        }
        Ok(now)
    };
    // Those that apply alone first, then those that need them.
    let mut order: Vec<usize> = (0..patches.len()).filter(|i| made[*i].is_some()).collect();
    order.extend((0..patches.len()).filter(|i| made[*i].is_none()));
    let judge = |text: &str| -> Result<(Found, Model)> {
        let used = ws.used(file, text)?;
        let (model, map) = tuml::parse_located_with(text, &used)
            .map_err(|e| Error::Fault(format!("the merged text does not read: {e}")))?;
        let sources = crate::report::Sources {
            model: Some((file, text)),
            patch: None,
            map: Some(&map),
        };
        let answer = tools.model(&tuml::workspace::compose(&model, &used))?;
        Ok((Found::gate(answer, &sources), model))
    };
    let holds = |set: &[usize]| -> Result<bool> {
        match join(set) {
            Ok(text) => Ok(judge(&text)?.0.no_error()),
            Err(_) => Ok(false),
        }
    };
    let mut applied: Vec<usize> = Vec::new();
    let mut held: Vec<Held> = Vec::new();
    if holds(&order)? {
        applied.clone_from(&order);
    } else {
        for &i in &order {
            let mut with = applied.clone();
            with.push(i);
            if holds(&with)? {
                applied = with;
                continue;
            }
            // The smallest set found that fails with it.
            let mut fails = |s: &[usize]| -> Result<bool> {
                let mut set: Vec<usize> = s.iter().map(|k| applied[*k]).collect();
                set.push(i);
                Ok(!holds(&set)?)
            };
            let with = if applied.is_empty() || fails(&[])? {
                Vec::new()
            } else {
                let all = (0..applied.len()).collect();
                let few = smallest(all, &mut fails)?;
                few.into_iter().map(|k| applied[k]).collect()
            };
            let mut set = with.clone();
            set.push(i);
            let (found, conflicts) = match join(&set) {
                Ok(text) => (judge(&text)?.0, Vec::new()),
                Err((_, c)) if !c.is_empty() => (crate::conflicts::found(&c, &[], (file, "")), c),
                Err(_) => {
                    let a = on(&base, i, tools)?;
                    (a.found, a.conflicts)
                }
            };
            held.push(Held {
                patch: i,
                with,
                found,
                conflicts,
            });
        }
    }
    let text = join(&applied).map_err(|_| Error::Fault("what held does not hold again".into()))?;
    let (found, model) = judge(&text)?;
    let mut run = Run::new("apply", file);
    let names =
        |set: &[usize]| -> Vec<&str> { set.iter().map(|i| patches[*i].0.as_str()).collect() };
    let all: Vec<Value> = held
        .iter()
        .map(|h| {
            json!({
                "patch": patches[h.patch].0,
                "with": names(&h.with),
                "problems": crate::contract::normalised(h.found.problems(tools.lexicon)),
                "conflicts": h.conflicts,
            })
        })
        .collect();
    run.set("patches", json!(names(&applied)));
    run.set("held", all.into());
    Ok(Several {
        run,
        text,
        model: Some(model),
        applied,
        held,
        found,
    })
}

/// A patch written for the model of today.
#[derive(Debug, Clone)]
pub struct Rebased {
    pub patch: String,
    /// Whether its operations are the author's own; otherwise they are what
    /// is left to do on this model.
    pub kept: bool,
    pub notes: Vec<String>,
    /// What the gate says of the model once it is applied.
    pub found: Found,
}

/// Rewrite a patch for the text of `file` as it is now: `base` is the model
/// it was written against, when it does not say. A conflict, or a patch that
/// no longer changes anything, is a result of `apply` that says why.
pub fn rebase(
    ws: &Workspace,
    file: &str,
    (name, text): (&str, &str),
    base: Option<String>,
    tools: &Tools<'_>,
) -> Result<std::result::Result<Rebased, applying::Applied>> {
    let text = &*tuml::patch_json::text_of(text);
    if base.is_none() && !original::is_recorded(text) {
        return Err(Error::unread(format!(
            "{name} does not say what it was written against: give that model too"
        )));
    }
    let now = ws.text(file)?;
    let options = Options {
        base,
        ..Options::default()
    };
    let done = applying::apply(
        ws,
        file,
        (name, text),
        options,
        tools,
        &mut Notes::default(),
    )?;
    if !done.found.no_error() || done.moved.is_some() {
        return Ok(Err(done));
    }
    let after = &done.texts[0].1;
    let used = ws.used(file, after)?;
    let own = original::without(text).map_err(|e| Error::unread(e.to_string()))?;
    let same =
        tuml::apply_all_with(&now, &own, &used).is_ok_and(|(m, _)| Some(&m) == done.model.as_ref());
    let patch = if same {
        own
    } else {
        as_patch(&now, after, &used).map_err(|e| Error::unread(format!("{name}: {e}")))?
    };
    let patch = applying::record(ws, file, &now, &patch)?;
    let notes = done.run.extra.get("notes").and_then(Value::as_array);
    let notes = notes.into_iter().flatten().filter_map(Value::as_str);
    Ok(Ok(Rebased {
        patch,
        kept: same,
        found: done.found,
        notes: notes.map(str::to_string).collect(),
    }))
}
