//! A transformation with its metamodels, found by their model names: next
//! to the transformation, then in `model/self/`, then among those built in.

use qed_model::ir::Model;
use qed_model::transformation::Transformation;
use qed_model::tuml;

use crate::{Error, Result, Workspace};

/// The metamodel of that name, with its packages.
fn metamodel(ws: &Workspace, near: &str, name: &str) -> Result<Model> {
    for models in [ws.models_beside(near), ws.models_in("model/self")] {
        let Some(text) = models.text(name) else {
            continue;
        };
        // With its packages: `Qed` uses `Expressions` (step 32b).
        let used =
            tuml::workspace::used_models_among(&models, text.to_string()).map_err(Error::unread)?;
        let model = models.parse(name).map_err(Error::unread)?;
        return Ok(tuml::workspace::compose(&model, &used));
    }
    // Away from qed's repository: the one built into it.
    if let Some(model) = qed_model::metamodels::named(name) {
        return Ok(model.clone());
    }
    Err(Error::unread(format!(
        "no metamodel {name} next to {near} or in model/self"
    )))
}

/// The transformation in `text`, called `file`, and its metamodels: sources,
/// then target.
pub fn load(ws: &Workspace, file: &str, text: &str) -> Result<(Transformation, Vec<Model>, Model)> {
    let t = tuml::transformation::parse_all(text).map_err(|e| Error::unread_all(file, &e))?;
    let sources = t
        .sources
        .iter()
        .map(|s| metamodel(ws, file, s))
        .collect::<Result<Vec<_>>>()?;
    let target = metamodel(ws, file, &t.target)?;
    Ok((t, sources, target))
}

/// `qed check` on a transformation: its name when it is well formed.
pub fn check(ws: &Workspace, file: &str, text: &str) -> Result<String> {
    let (t, sources, target) = load(ws, file, text)?;
    let refs: Vec<&Model> = sources.iter().collect();
    qed_transform::check(&t, &refs, &target).map_err(|e| Error::unread(format!("{file}: {e}")))?;
    Ok(t.name)
}
