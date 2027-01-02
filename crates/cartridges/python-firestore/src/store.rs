//! The store the transformation `model/transformations/document-store.tuml`
//! makes of a model and a profile (step 56c): its collections, their fields
//! and references, the objects inside documents, the queries, and what has
//! no form in Firestore. The rights are still read in this crate. What
//! it makes is checked against the Python every store of the repository was
//! recorded to give.

use std::sync::LazyLock;

use qed_cartridge_api::bounded::unsupported;
use qed_cartridge_api::{CartridgeError, pattern};
use qed_mda::Profile;
use qed_model::documentstore::DocumentStore;
use qed_model::ir::{Model, Pattern, Unit};
use qed_model::transformation::Transformation;
use qed_model::{metamodels, tuml};
use qed_transform::Stopped;

static STORE: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!(
        "../../../../model/transformations/document-store.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/document-store.tuml: {e}"))
});

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("python-firestore: {e}"))
}

/// A unit without the resolution that a lowered model names (`metres with 2
/// decimals`).
fn unit(unit: &Unit, decimals: Option<i64>) -> String {
    let resolution = decimals.map(|d| format!(" with {d} decimals"));
    let name = resolution.and_then(|r| unit.name.strip_suffix(r.as_str()));
    name.unwrap_or(&unit.name).to_string()
}

/// The lengths a pattern fixes, where the model states none (`2 uppercase
/// letters`: exactly 2 characters).
fn lengths(p: &Pattern, fewest: &mut Option<i64>, most: &mut Option<i64>) {
    *most = most.or_else(|| pattern::longest(p));
    *fewest = fewest.or_else(|| Some(pattern::shortest(p)).filter(|n| *n > 0));
}

/// The model with what a transformation cannot compute: each pattern as one
/// text, its regular expression, with the lengths it fixes; the units.
fn readable(model: &Model) -> Result<Model, CartridgeError> {
    let mut out = model.clone();
    for a in out.classes.iter_mut().flat_map(|c| &mut c.attrs) {
        if let Some(u) = &mut a.unit {
            u.name = unit(u, a.decimals);
        }
        let Some(id) = &a.format else { continue };
        let Some(f) = pattern::find(model, id) else {
            return Err(unsupported(
                &a.id,
                format!("`{}`: its text format {id} is not in the model", a.name),
            ));
        };
        lengths(f.pattern, &mut a.minimum_length, &mut a.length);
    }
    for q in &mut out.queries {
        for p in &mut q.params {
            if let Some(u) = &mut p.unit {
                u.name = unit(u, p.decimals);
            }
            let Some(id) = &p.format else { continue };
            let Some(f) = pattern::find(model, id) else {
                return Err(unsupported(
                    &q.id,
                    format!("`{}`: its text format {id} is not in the model", p.name),
                ));
            };
            lengths(f.pattern, &mut p.minimum_length, &mut p.length);
        }
    }
    pattern::as_texts(&mut out);
    Ok(out)
}

/// The store the transformation makes of a model under a profile.
pub(crate) fn made(model: &Model, profile: &Profile) -> Result<DocumentStore, CartridgeError> {
    let target = serde_json::to_value(qed_cartridge_api::targets::python()).map_err(fail)?;
    let value = qed_transform::run_or_refuse(
        &STORE,
        None,
        &[
            metamodels::qed(),
            metamodels::profile(),
            metamodels::target(),
        ],
        metamodels::document_store(),
        &[
            serde_json::to_value(readable(model)?).map_err(fail)?,
            serde_json::to_value(profile.to_model()).map_err(fail)?,
            target,
        ],
    )
    .map_err(|e| match e {
        // Every reason at once: the first is the error, the others follow.
        Stopped::Refused(all) => {
            let all = all.join("\n");
            let (element, reason) = all.split_once(": ").unwrap_or((&model.name, &all));
            unsupported(element, reason)
        }
        Stopped::Failed(why) => CartridgeError::Transformation(why),
    })?;
    let mut store: DocumentStore = serde_json::from_value(value).map_err(fail)?;
    for c in &mut store.collections {
        c.title = c.collection.replace('_', " ");
    }
    for q in &mut store.queries {
        let shown = q.description.take();
        q.description = shown.map(|d| d.trim_end_matches('.').to_string());
    }
    Ok(store)
}
