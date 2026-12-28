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

/// The transformation of that name (`BoundedReading` in
/// `bounded-reading.tuml`), next to `file`, then in `model/transformations/`,
/// then among those built in.
fn used(
    ws: &Workspace,
    file: &str,
    name: &str,
) -> std::result::Result<Option<Transformation>, String> {
    let beside = file.rsplit_once(['/', '\\']).map_or(".", |(dir, _)| dir);
    for dir in [beside, "model/transformations"] {
        let path = format!("{dir}/{}.tuml", qed_model::naming::kebab(name));
        let path = path.strip_prefix("./").unwrap_or(&path);
        if let Some(text) = ws.text_if_any(path).map_err(|e| e.to_string())? {
            return tuml::transformation::parse(&text)
                .map(Some)
                .map_err(|e| format!("{path}: {e}"));
        }
    }
    // Away from qed's repository: the one built into it.
    qed_transform::built_in(name).transpose()
}

/// The transformation in `text`, called `file`, with those it uses (next to
/// it, then in `model/transformations/`) read into it, and its metamodels:
/// sources, then target. One without a target makes nothing: its target is
/// a metamodel without classes.
pub fn load(ws: &Workspace, file: &str, text: &str) -> Result<(Transformation, Vec<Model>, Model)> {
    let t = tuml::transformation::parse_all(text).map_err(|e| Error::unread_all(file, &e))?;
    let t = qed_transform::using(t, &|name| used(ws, file, name).transpose())
        .map_err(|e| Error::unread(format!("{file}: {e}")))?;
    let sources = t
        .sources
        .iter()
        .map(|s| metamodel(ws, file, s))
        .collect::<Result<Vec<_>>>()?;
    let target = match &t.target {
        Some(name) => metamodel(ws, file, name)?,
        None => {
            tuml::parse("Model Nothing, version 1.\n").map_err(|e| Error::unread(e.to_string()))?
        }
    };
    Ok((t, sources, target))
}

/// `qed check` on a transformation: its name when it is well formed.
pub fn check(ws: &Workspace, file: &str, text: &str) -> Result<String> {
    let (t, sources, target) = load(ws, file, text)?;
    let refs: Vec<&Model> = sources.iter().collect();
    qed_transform::check(&t, &refs, &target).map_err(|e| Error::unread(format!("{file}: {e}")))?;
    Ok(t.name)
}
