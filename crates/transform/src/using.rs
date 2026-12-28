//! Transformations that use others (`using BoundedReading`), as models use
//! models: what several transformations read of their inputs alike is
//! written once (steps 54d and 56c).

use std::collections::BTreeSet;

use qed_model::transformation::Transformation;
use qed_model::tuml;

/// The transformations qed's own ones use, by name: read from the files of
/// `model/transformations/`, compiled in.
const SHIPPED: &[(&str, &str)] = &[(
    "BoundedReading",
    include_str!("../../../model/transformations/bounded-reading.tuml"),
)];

/// A transformation of qed's own, parsed, with those it uses read into it.
pub fn shipped(text: &str) -> Result<Transformation, String> {
    let t = tuml::transformation::parse(text).map_err(|e| e.to_string())?;
    using(t, &built_in)
}

/// The transformation of that name among those qed's own ones use.
pub fn built_in(name: &str) -> Option<Result<Transformation, String>> {
    SHIPPED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| tuml::transformation::parse(text).map_err(|e| format!("{name}: {e}")))
}

/// The transformation with the derived attributes, mappings and refusals of
/// those it uses after its own, as if they were written in it, and no use
/// left. `find` gives a transformation by its name, if there is one. Those
/// used must read the same source metamodels in the same order, for a class
/// name to mean the same in both, and make the same target or none. The
/// transformation's own definition of an attribute of a class stands instead
/// of theirs.
pub fn using(
    mut t: Transformation,
    find: &dyn Fn(&str) -> Option<Result<Transformation, String>>,
) -> Result<Transformation, String> {
    let mut read = BTreeSet::from([t.name.clone()]);
    let mut pending: Vec<String> = std::mem::take(&mut t.uses);
    pending.reverse();
    while let Some(name) = pending.pop() {
        if !read.insert(name.clone()) {
            continue;
        }
        let mut u = find(&name)
            .ok_or_else(|| format!("no transformation {name}, which {} uses", t.name))??;
        if u.sources != t.sources {
            return Err(format!(
                "{name} reads {}, and {}, which uses it, {}: they must read the same metamodels in the same order",
                u.sources.join(", "),
                t.name,
                t.sources.join(", ")
            ));
        }
        if u.target.is_some() && u.target != t.target {
            return Err(format!(
                "{name} makes a {}, and {}, which uses it, another metamodel",
                u.target.as_deref().unwrap_or_default(),
                t.name
            ));
        }
        pending.extend(u.uses.drain(..).rev());
        for d in u.derived {
            let own = t
                .derived
                .iter()
                .any(|e| e.name == d.name && e.class == d.class && e.model == d.model);
            if !own {
                t.derived.push(d);
            }
        }
        t.mappings.append(&mut u.mappings);
        t.refusals.append(&mut u.refusals);
    }
    Ok(t)
}
