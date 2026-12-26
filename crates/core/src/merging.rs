//! `qed merge`: two changes of one model as one model (roadmap step 61b).
//! The merge itself is `qed_model::merging`; here the gate judges the result,
//! and when it refuses what each side alone would pass, the smallest set of
//! changes found that breaks the rule is named.

use std::collections::BTreeSet;

use qed_model::clock;
use qed_model::ir::{Diagnostic, Model, Severity};
use qed_model::library::Conflict;
use qed_model::merging::{self, Merge, Take, Takes};
use qed_model::rules::MergeRule;
use qed_model::tuml::{self, workspace::compose};
use serde_json::json;

use crate::contract::Run;
use crate::found::Found;
use crate::gate::Tools;
use crate::report::{Format, Sources};
use crate::{Error, Result, Workspace, conflicts};

/// The most models the gate is asked about to find a smallest set.
const TRIES: usize = 200;

/// What `merge` gives.
#[derive(Debug, Clone)]
pub struct Merged {
    pub run: Run,
    pub found: Found,
    /// The merged text; with conflicts, both sides of each stand between
    /// marks that no model reads.
    pub text: String,
    /// The merged model, when nothing is asked.
    pub model: Option<Model>,
    pub conflicts: Vec<Conflict>,
    /// What merges and deserves a look.
    pub surprising: Vec<Conflict>,
    pub notes: Vec<String>,
}

impl Merged {
    pub fn render(&self, format: Format, tools: &Tools<'_>) -> String {
        let mut out = self.found.render(format, &self.run, tools.lexicon);
        if format != Format::Json {
            out += &conflicts::sides(&self.conflicts, format, conflicts::Of::Merge);
            for n in &self.notes {
                out += &match format {
                    Format::Markdown => format!("\n- {n}\n"),
                    _ => format!("qed: {n}\n"),
                };
            }
        }
        out
    }
}

/// Decisions as they are written: `Order.quantity=theirs`.
pub fn takes<'a>(all: impl IntoIterator<Item = &'a str>) -> std::result::Result<Takes, String> {
    let read = |t: &str| {
        let (element, take) = t.rsplit_once('=')?;
        Some((element.to_string(), Take::of(take)?))
    };
    all.into_iter()
        .map(|t| read(t).ok_or_else(|| format!("{t}: write ELEMENT=ours, theirs or wider")))
        .collect()
}

/// Merge `ours` and `theirs`, changed from `base`: texts of the model called
/// `file`, beside which the models it uses are found.
pub fn merge(
    ws: &Workspace,
    file: &str,
    [base, ours, theirs]: [&str; 3],
    takes: &Takes,
    tools: &Tools<'_>,
) -> Result<Merged> {
    let used = used(ws, file, [base, ours, theirs])?;
    clock::look();
    let done = merging::merge_taking(base, ours, theirs, &used, takes)
        .map_err(|e| Error::unread(format!("{file}: {e}")))?;
    clock::look();
    let mut run = Run::new("merge", file);
    run.set("notes", json!(done.notes));
    let mut out = Merged {
        run,
        found: Found::default(),
        text: done.text.clone(),
        model: None,
        conflicts: done.conflicts.clone(),
        surprising: Vec::new(),
        notes: done.notes.clone(),
    };
    if out.conflicts.is_empty() {
        judge(&done, [ours, theirs], &used, tools, file, &mut out)?;
    } else {
        candidates(
            &mut out.conflicts,
            &done,
            [base, ours, theirs],
            (&used, takes),
            tools,
        )?;
        out.found = conflicts::found(&out.conflicts, &[], (file, ""));
    }
    out.run.set("text", json!(out.text));
    out.run.set("conflicts", json!(out.conflicts));
    out.run.set("surprising", json!(out.surprising));
    Ok(out)
}

/// The most conflicts candidates are looked for: beyond, a person starts
/// with these.
const DECIDED: usize = 12;

/// For each conflict, what can be taken that brings no new problem: each is
/// tried, the other conflicts left as the base has them, and the gate asked.
fn candidates(
    all: &mut [Conflict],
    done: &Merge,
    [base, ours, theirs]: [&str; 3],
    (used, takes): (&[Model], &Takes),
    tools: &Tools<'_>,
) -> Result<()> {
    let ask = |m: &Model| -> Result<BTreeSet<(String, String)>> {
        clock::look();
        Ok(errors(&tools.model(&compose(m, used))?.unwrap_or_default()))
    };
    let already = ask(&done.model)?;
    let alone = all.len() == 1;
    for c in all.iter_mut().take(DECIDED) {
        let mut tried = Vec::new();
        for take in Take::ALL {
            let mut takes = takes.clone();
            takes.insert(c.element.clone(), take);
            let Ok(m) = merging::merge_taking(base, ours, theirs, used, &takes) else {
                continue;
            };
            let left = ask(&m.model)?;
            // What is left may come from the conflicts still open.
            if left.is_empty() || (!alone && left.is_subset(&already)) {
                tried.push((left.len(), take));
            }
        }
        let best = tried.iter().map(|t| t.0).min();
        let best = tried.iter().filter(|t| Some(t.0) == best);
        c.candidates = best.map(|t| t.1.name().to_string()).collect();
    }
    Ok(())
}

/// The models any of the three texts uses: a side may use one more.
fn used(ws: &Workspace, file: &str, texts: [&str; 3]) -> Result<Vec<Model>> {
    let mut names: Vec<String> = Vec::new();
    for t in texts {
        for n in tuml::workspace::uses_of(t) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let header = format!("Model Merged, version 1, uses {}.\n", names.join(" and "));
    ws.used(file, &header)
}

fn errors(all: &[Diagnostic]) -> BTreeSet<(String, String)> {
    all.iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.rule.clone(), d.element.clone()))
        .collect()
}

/// Ask the gate about the merged model, and find what only both changes break.
fn judge(
    done: &Merge,
    sides: [&str; 2],
    used: &[Model],
    tools: &Tools<'_>,
    file: &str,
    out: &mut Merged,
) -> Result<()> {
    let ask = |m: &Model| tools.model(&compose(m, used));
    let answer = ask(&done.model)?;
    let broken = errors(answer.as_deref().unwrap_or_default());
    let (_, map) = tuml::parse_located_with(&done.text, used)
        .map_err(|e| Error::Fault(format!("the merged text does not read: {e}")))?;
    let sources = Sources {
        model: Some((file, &done.text)),
        patch: None,
        map: Some(&map),
    };
    out.found = Found::gate(answer.clone(), &sources);
    if broken.is_empty() {
        out.model = Some(done.model.clone());
        out.surprising.clone_from(&done.surprising);
        for s in &out.surprising {
            out.found.diagnostics.push(Diagnostic {
                element: s.element.clone(),
                rule: s.rule.clone(),
                severity: Severity::Warning,
                message: s.sentence.clone(),
                hint: None,
            });
            out.found.locations.push(None);
        }
        return Ok(());
    }
    // What a side breaks alone is not of the merge.
    let mut alone = BTreeSet::new();
    for side in sides {
        let m = tuml::parse_with(side, used).map_err(|e| Error::unread(e.to_string()))?;
        alone.extend(errors(&ask(&m)?.unwrap_or_default()));
    }
    let mut left = TRIES;
    let mut sets: Vec<Conflict> = Vec::new();
    for (rule, element) in broken.difference(&alone) {
        let mut breaks = |chosen: &[usize]| -> Result<bool> {
            clock::look();
            if left == 0 {
                return Ok(false);
            }
            let Some(m) = done.model_with(chosen) else {
                return Ok(false);
            };
            left -= 1;
            let found = errors(&ask(&m)?.unwrap_or_default());
            Ok(found.contains(&(rule.clone(), element.clone())))
        };
        let all: Vec<usize> = (0..done.changes.len()).collect();
        let smallest = smallest(all, &mut breaks)?;
        let changes: Vec<String> = smallest
            .iter()
            .map(|i| {
                let c = &done.changes[*i];
                let who = ["one", "the other"][c.side];
                format!("{who} {}", c.sentence)
            })
            .collect();
        sets.push(Conflict {
            rule: MergeRule::MTogether.code(),
            element: element.clone(),
            property: None,
            sentence: format!(
                "each change alone keeps {rule}, and together they break it: {}",
                changes.join("; ")
            ),
            base: None,
            ours: None,
            theirs: None,
            dependents: Vec::new(),
            changes,
            candidates: Vec::new(),
        });
    }
    let more = conflicts::found(&sets, &[], (file, ""));
    out.found.diagnostics.extend(more.diagnostics);
    out.found.locations.extend(more.locations);
    out.conflicts = sets;
    Ok(())
}

/// The smallest set found that `fails`: none of it can be left out (delta
/// debugging, `ddmin`). `all` is known to fail.
pub(crate) fn smallest(
    all: Vec<usize>,
    fails: &mut dyn FnMut(&[usize]) -> Result<bool>,
) -> Result<Vec<usize>> {
    let (mut now, mut parts) = (all, 2);
    while now.len() > 1 {
        let size = now.len().div_ceil(parts);
        let chunks: Vec<Vec<usize>> = now.chunks(size).map(<[usize]>::to_vec).collect();
        let mut next = None;
        for c in &chunks {
            if fails(c)? {
                next = Some((c.clone(), 2));
                break;
            }
        }
        if next.is_none() && chunks.len() > 2 {
            for c in &chunks {
                let rest: Vec<usize> = now.iter().copied().filter(|i| !c.contains(i)).collect();
                if fails(&rest)? {
                    next = Some((rest, (chunks.len() - 1).max(2)));
                    break;
                }
            }
        }
        match next {
            Some((set, n)) => (now, parts) = (set, n),
            None if size == 1 => break,
            None => parts = (parts * 2).min(now.len()),
        }
    }
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_set_leaves_out_what_does_not_matter() {
        let mut asked = 0;
        let mut fails = |s: &[usize]| {
            asked += 1;
            Ok([3, 11].iter().all(|i| s.contains(i)))
        };
        assert_eq!(smallest((0..16).collect(), &mut fails).unwrap(), [3, 11]);
        assert!(asked < 60, "{asked}");
        let one = smallest((0..9).collect(), &mut |s| Ok(s.contains(&4))).unwrap();
        assert_eq!(one, [4]);
    }
}
