//! Refusals: the inputs a transformation has no output for, checked on the
//! inputs before the output is made and on the output after.

use super::*;

/// Where the class of a refusal is.
pub(crate) enum Refused<'a> {
    /// A source metamodel (by position) and the class.
    Source(usize, &'a str),
    Target,
}

/// The refusals of the target's classes, on the output: it is read again
/// as an input of the target metamodel, and named by its class.
pub(crate) fn check_output(
    t: &Transformation,
    target: &Model,
    refusals: &[&Refusal],
    output: &Value,
) -> Result<Vec<String>, String> {
    if refusals.is_empty() {
        return Ok(Vec::new());
    }
    // Every slot is the target metamodel, so its classes are found as a
    // source's and the target's alike.
    let models = vec![target; t.sources.len() + 1];
    let mut r = Run {
        t,
        classes: super::lookup::classes(&models),
        models,
        ids: BTreeMap::new(),
        depth: std::cell::Cell::new(0),
        deepest: std::cell::Cell::new(0),
        derived: super::lookup::Derived::default(),
        inside: super::lookup::Inside::default(),
        names: super::lookup::Names::default(),
        globals: Vec::new(),
        made: std::cell::Cell::new(0),
    };
    let root = target
        .classes
        .first()
        .ok_or_else(|| format!("the metamodel {} has no class", target.name))?;
    let v = r.object(0, &root.name, output)?;
    let all = r.index(&v)?;
    r.globals.push((variable(&root.name), v));
    let mut out = Vec::new();
    for f in refusals {
        out.extend(r.refusals(f, &f.class, &all)?);
    }
    Ok(out)
}

/// The target metamodel, in an error.
fn target_model(t: &Transformation) -> &str {
    t.target.as_deref().unwrap_or("the target")
}

impl<'a> Run<'a> {
    /// Whether a refusal is of a source class (and which) or of the target.
    pub(crate) fn refused_class(&self, f: &'a Refusal) -> Result<Refused<'a>, String> {
        let target = self.models.len() - 1;
        if f.model.is_some() && f.model == self.t.target {
            return self
                .class(target, &f.class)
                .map(|_| Refused::Target)
                .ok_or_else(|| format!("no class {} in {}", f.class, target_model(self.t)));
        }
        match self.source_class_in(&f.class, f.model.as_deref()) {
            Ok((k, c)) => Ok(Refused::Source(k, c)),
            Err(_) if f.model.is_none() && self.class(target, &f.class).is_some() => {
                Ok(Refused::Target)
            }
            Err(e) => Err(e),
        }
    }

    /// The objects of `class` among `all` (every object within a root)
    /// that `f` refuses, each as `element: reason`.
    pub(crate) fn refusals(
        &self,
        f: &Refusal,
        class: &str,
        all: &[V<'a>],
    ) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for o in all {
            let V::Obj(m, c, fields) = o else { continue };
            if !self.is_a(*m, c, class) {
                continue;
            }
            let scope = vec![(variable(&f.class), o.clone())];
            let context = |e: String| format!("Refuse {}: {e}", f.class);
            if !self.truth(&f.condition, &scope).map_err(context)? {
                continue;
            }
            let element = match &f.element {
                Some(e) => self.eval(e, &scope).map_err(context)?,
                None => match (fields.get("id"), fields.get("name")) {
                    (Some(Value::String(id)), _) => V::Text(id.clone()),
                    (_, Some(Value::String(n))) => V::Text(format!("{} {n}", words(&variable(c)))),
                    _ => V::Text(words(&variable(c))),
                },
            };
            let message = self.eval(&f.message, &scope).map_err(context)?;
            let text = |v: V<'a>| match v {
                V::Text(s) => Ok(s),
                V::Int(n) => Ok(n.to_string()),
                other => Err(context(format!(
                    "a reason is a text, found {}",
                    shape(&other)
                ))),
            };
            out.push(format!("{}: {}", text(element)?, text(message)?));
        }
        Ok(out)
    }
}
