//! Lift edits of generated code back into the model (roadmap step 18c).
//!
//! Someone edits code that qed generated: a limit, a name, a comparison,
//! a description. The edit must become a model patch, or be refused, so
//! that the model stays the source. Writing an inverse for every printer of
//! every cartridge would be large and would drift from the printers, so the
//! lift uses the printers themselves: it proposes small changes of the
//! model text that could explain each changed region of the code (the
//! number, name, comparison or phrase it shows), regenerates, and keeps a
//! change when the code comes closer to the edited code. The result is
//! accepted only when regeneration reproduces every edited region of the
//! code exactly, so the lens laws hold by construction:
//!
//! - **GetPut:** code that matches the model lifts to no patch.
//! - **PutGet:** `gen(apply(M, lift(M, C)))` equals `C` on every edited
//!   region, checked, never assumed; and equals `C` everywhere when the
//!   edit was complete (every place derived from the changed element was
//!   edited alike). Otherwise the other places are reported: regenerating
//!   propagates the edit to them, as the model says it must.
//!
//! Anything the search cannot reproduce is refused with the regions left
//! over; the caller traces them to model elements and runs the gate on the
//! lifted model. The search is deterministic: candidates come in a fixed
//! order and ties keep the first.

pub mod candidates;
pub mod diff;

pub use diff::{Files, Hunk, distance, hunks};

use qed_model::ir::Model;
use qed_model::patches::{Operation, Patch};
use qed_model::tuml;
use std::collections::BTreeSet;

/// At most this many accepted steps of the search.
const MAX_STEPS: usize = 64;

/// What lifting found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lifted {
    /// The code matches the model.
    Unchanged,
    /// The lifted model and the patch to it. Regenerating reproduces every
    /// edited region exactly; `propagated` are the other places the patch
    /// changes, derived from the same model elements (the range comment
    /// above an edited check, the same check in another cartridge's code).
    Patch {
        model: String,
        patch: String,
        propagated: Vec<Hunk>,
    },
    /// Edited regions that no model change reproduces, against the code of
    /// the closest model found.
    Refused { unexplained: Vec<Hunk> },
}

/// The edited regions of each file: line ranges of the edited code
/// (half-open, 1-based; empty where lines were deleted).
type Regions = std::collections::BTreeMap<String, Vec<(usize, usize)>>;

fn regions(edits: &[Hunk]) -> Regions {
    let mut out = Regions::new();
    for h in edits {
        out.entry(h.file.clone())
            .or_default()
            .push((h.new_line, h.new_line + h.new.len()));
    }
    out
}

/// Whether a hunk between regenerated and edited code touches an edited
/// region.
fn in_region(h: &Hunk, regions: &Regions) -> bool {
    let (a, b) = (h.new_line, h.new_line + h.new.len());
    regions.get(&h.file).is_some_and(|rs| {
        rs.iter().any(|&(s, e)| match (a == b, s == e) {
            (true, true) => a == s,
            (true, false) => s <= a && a < e,
            (false, true) => a <= s && s < b,
            (false, false) => a < e && s < b,
        })
    })
}

/// How far regenerated code is from the edited code: the cost of the
/// edited regions not yet reproduced, then the cost of the changes
/// elsewhere.
fn score(files: &Files, edited: &Files, regions: &Regions) -> (usize, usize) {
    let mut out = (0, 0);
    for h in hunks(files, edited) {
        if in_region(&h, regions) {
            out.0 += h.cost();
        } else {
            out.1 += h.cost();
        }
    }
    out
}

/// Lift edited code into a patch of `model_text`. `generate` runs the
/// cartridges on a model; it is called once per candidate.
pub fn lift(
    model_text: &str,
    generate: &dyn Fn(&Model) -> Result<Files, String>,
    edited: &Files,
) -> Result<Lifted, String> {
    let start = canonical(model_text).ok_or("the model does not parse")?;
    let start_model = tuml::parse(&start).map_err(|e| e.to_string())?;
    let first = generate(&start_model)?;
    let edits = hunks(&first, edited);
    if edits.is_empty() {
        return Ok(Lifted::Unchanged);
    }
    let regions = regions(&edits);
    let mut d = score(&first, edited, &regions);
    let mut cur = start.clone();
    let mut code = first;
    let mut seen = BTreeSet::from([start.clone()]);
    for _ in 0..MAX_STEPS {
        if d == (0, 0) {
            break;
        }
        let mut best: Option<((usize, usize), String, Files)> = None;
        for h in hunks(&code, edited) {
            for c in candidates::for_hunk(&cur, &h) {
                let Some(text) = canonical(&c) else { continue };
                if !seen.insert(text.clone()) || !same_shape(&start, &text) {
                    continue;
                }
                let Ok(model) = tuml::parse(&text) else {
                    continue;
                };
                let Ok(files) = generate(&model) else {
                    continue;
                };
                let e = score(&files, edited, &regions);
                // Only a model that a patch reaches (`Replace:` of
                // declarations in place) is a step.
                if e < best.as_ref().map_or(d, |b| b.0) && patch_between(&start, &text).is_ok() {
                    best = Some((e, text, files));
                }
            }
        }
        let Some((e, text, files)) = best else { break };
        (d, cur, code) = (e, text, files);
    }
    let left = hunks(&code, edited);
    if d.0 > 0 {
        return Ok(Lifted::Refused {
            unexplained: left
                .into_iter()
                .filter(|h| in_region(h, &regions))
                .collect(),
        });
    }
    let patch = patch_between(&start, &cur)?;
    Ok(Lifted::Patch {
        model: cur,
        patch,
        propagated: left,
    })
}

/// The canonical text of a model, if it parses.
pub fn canonical(text: &str) -> Option<String> {
    tuml::print(&tuml::parse(text).ok()?).ok()
}

/// A patch from one canonical model text to another that differs in some
/// declarations: `Replace:` with each changed declaration. The patch is
/// checked: applying it to `old` gives `new`.
pub fn patch_between(old: &str, new: &str) -> Result<String, String> {
    let (a, b) = (blocks(old), blocks(new));
    if a.len() != b.len() || a.first() != b.first() {
        return Err(
            "the edit changes the model's header or its list of declarations, which a lift does not do"
                .into(),
        );
    }
    let header = a.first().ok_or("an empty model")?;
    let first = header.lines().next().unwrap_or_default();
    // `Model Shop, version 2, uses …`: its name and version.
    let mut head = first
        .strip_prefix("Model ")
        .and_then(|r| r.strip_suffix('.'))
        .ok_or("the model has no header line")?
        .split(", ");
    let model = head.next().unwrap_or_default().to_string();
    let version = head
        .next()
        .and_then(|v| v.strip_prefix("version "))
        .and_then(|v| v.parse().ok())
        .ok_or("the model's header has no version")?;
    let changed: Vec<String> = a
        .iter()
        .zip(&b)
        .filter(|(x, y)| x != y)
        .map(|p| p.1.trim_end_matches('\n').to_string())
        .collect();
    let operations = if changed.is_empty() {
        Vec::new()
    } else {
        vec![Operation::Replacement {
            declarations: changed,
        }]
    };
    // Written by the printing grammar of patches (step 56a).
    let patch = qed_model::patch_printer::print(&Patch {
        model,
        version,
        description: None,
        operations,
    })
    .ok_or("the lifted patch cannot be printed")?;
    let applied =
        tuml::apply(old, &patch).map_err(|e| format!("the lifted patch does not apply: {e}"))?;
    let applied = tuml::print(&applied).map_err(|e| e.to_string())?;
    if applied != new {
        return Err("the lifted patch does not reproduce the lifted model".into());
    }
    Ok(patch)
}

/// Whether a patch can turn one model into the other: the header (with the
/// model's description) and the number of declarations stay.
pub fn same_shape(old: &str, new: &str) -> bool {
    let (a, b) = (blocks(old), blocks(new));
    a.len() == b.len() && a.first() == b.first()
}

/// The top-level blocks of a canonical model text: separated by blank lines.
fn blocks(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|b| b.trim_matches('\n').to_string())
        .filter(|b| !b.is_empty())
        .collect()
}
