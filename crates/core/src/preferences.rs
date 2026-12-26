//! Preferences on instances (step 49): `qed check` evaluates every
//! preference on every instance of its class with the Lean evaluator
//! (`qed-check --evaluate`), and writes, for an instance that does not meet
//! a preference with a fix, the patch that applies the fix to the model
//! that writes the instance.

use serde::{Deserialize, Serialize};

use qed_model::ir::{Datum, Expr, Instance, Model, Slot};
use qed_model::tuml;

use crate::gate::{Question, Tools, canonical_text};
use crate::{Error, Result};

/// What a preference gives on one instance.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Evaluation {
    pub class: String,
    /// The preference's id in the IR (`Room.generousBedrooms`).
    pub element: String,
    pub instance: String,
    pub preference: String,
    /// `holds`, `fails`, `not applicable` or `unevaluated`.
    pub result: String,
    pub weight: i64,
    /// For an instance that fails a preference with a fix: the patch.
    #[serde(default)]
    pub fix: Option<String>,
}

/// The evaluations of the preferences of `composed` on its instances, with
/// the fixes as patches of the models in `models` that write the instances.
pub fn evaluate(composed: &Model, models: &[&Model], tools: &Tools<'_>) -> Result<Vec<Evaluation>> {
    if composed.preferences.is_empty() || composed.instances.is_empty() {
        return Ok(Vec::new());
    }
    let model = qed_model::lowering::for_gate(composed);
    let mut out: Vec<Evaluation> = tools
        .ask(Question::Evaluate, &canonical_text(&model)?)?
        .unwrap_or_default();
    for e in &mut out {
        if e.result == "fails" {
            e.fix = fix_patch(composed, models, e)?;
        }
    }
    Ok(out)
}

/// A value written in a fix, as an instance holds it.
fn datum(e: &Expr) -> Option<Datum> {
    Some(match e {
        Expr::IntLit { value } => Datum::IntDatum { value: *value },
        Expr::DecimalLit { value } => Datum::DecimalDatum {
            value: value.clone(),
        },
        Expr::StringLit { value } => Datum::TextDatum {
            value: value.clone(),
        },
        Expr::BoolLit { value } => Datum::BoolDatum { value: *value },
        Expr::EnumLit { literal } => Datum::LiteralDatum {
            literal: literal.clone(),
        },
        _ => return None,
    })
}

/// `Patch for MODEL …` replacing the instance with the fix's values.
fn fix_patch(composed: &Model, models: &[&Model], e: &Evaluation) -> Result<Option<String>> {
    let Some(p) = composed.preferences.iter().find(|p| p.id == e.element) else {
        return Ok(None);
    };
    if p.fix.is_empty() {
        return Ok(None);
    }
    let Some((owner, instance)) = models.iter().find_map(|m| {
        m.instances
            .iter()
            .find(|i| i.name == e.instance)
            .map(|i| (*m, i))
    }) else {
        return Ok(None);
    };
    let mut fixed: Instance = instance.clone();
    for a in &p.fix {
        let Some(value) = datum(&a.value) else {
            return Ok(None);
        };
        match fixed.slots.iter_mut().find(|s| s.feature == a.target) {
            Some(s) => s.value = value,
            None => fixed.slots.push(Slot {
                feature: a.target.clone(),
                value,
            }),
        }
    }
    let text = tuml::instance_text(&fixed).map_err(|err| Error::Fault(format!("{err:?}")))?;
    // Written by the printing grammar of patches (step 56a).
    let patch = qed_model::patches::Patch {
        model: owner.name.clone(),
        version: owner.version,
        description: None,
        operations: vec![qed_model::patches::Operation::Replacement {
            declarations: vec![text.trim_end_matches('\n').to_string()],
        }],
    };
    qed_model::patch_printer::print(&patch)
        .map(Some)
        .ok_or_else(|| Error::Fault("the patch cannot be printed".into()))
}

/// The evaluations in text: a count of each result, then each instance that
/// does not meet a preference.
pub fn text(evaluations: &[Evaluation]) -> String {
    if evaluations.is_empty() {
        return String::new();
    }
    let count = |r: &str| evaluations.iter().filter(|e| e.result == r).count();
    let mut s = format!(
        "preferences: {} hold, {} fail, {} not applicable, {} unevaluated\n",
        count("holds"),
        count("fails"),
        count("not applicable"),
        count("unevaluated")
    );
    for e in evaluations
        .iter()
        .filter(|e| e.result != "holds" && e.result != "not applicable")
    {
        s.push_str(&format!(
            "  {} {} {} \"{}\" (weight {}){}\n",
            e.class,
            e.instance,
            if e.result == "fails" {
                "does not meet"
            } else {
                "cannot be evaluated on"
            },
            e.preference,
            e.weight,
            if e.fix.is_some() {
                "; a fix is in `--format json`"
            } else {
                ""
            }
        ));
    }
    s
}
