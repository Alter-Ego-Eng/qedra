//! What a transformation is checked for before it runs: the names it uses
//! exist, no definition is hidden by one before it, every mapping sets every
//! attribute once, and every instance gives its class's fields in order.

use qed_model::transformation::Term;
use qed_model::tuml::names::words;

use crate::Run;

/// The phrases of the language read before `of`: an attribute added with one
/// of these names could never be read. (`first` is no name at all, and `the
/// last of` an object reads its attribute.)
const PHRASES: &[&str] = &[
    "number",
    "concatenation",
    "decimal",
    "snake case",
    "kebab case",
    "camel case",
    "constant case",
    "pascal case",
    "words",
    "plural",
    "article",
    "capital article",
    "single line",
    "sentence case",
    "phrase",
];

/// The names a transformation uses exist, and every mapping sets every
/// attribute of the class it makes, once.
pub(crate) fn check_names(r: &Run<'_>) -> Result<(), String> {
    let target = r.models.len() - 1;
    if let (None, Some(m)) = (&r.t.target, r.t.mappings.first()) {
        return Err(format!(
            "{} names no target metamodel (`from … to …`), so it cannot make a {}",
            r.t.name, m.made
        ));
    }
    for (i, d) in r.t.derived.iter().enumerate() {
        let (k, class) = r.source_class_in(&d.class, d.model.as_deref())?;
        if let Some(phrase) = PHRASES.iter().find(|p| **p == words(&d.name)) {
            return Err(format!(
                "\"the {phrase} of\" a {} could never be read: \"the {phrase} of\" has a meaning of its own in transformations; choose another name",
                d.class
            ));
        }
        // The first definition that applies is taken: one after another
        // of the same name for the same class or a class above it would
        // never be.
        for e in &r.t.derived[..i] {
            if e.name == d.name
                && let Ok((ke, above)) = r.source_class_in(&e.class, e.model.as_deref())
                && ke == k
                && r.is_a(k, class, above)
            {
                return Err(format!(
                    "\"the {} of\" a {} is never used: the definition for a {} comes first, and the first that applies is taken (put the one for a {} first)",
                    words(&d.name),
                    d.class,
                    e.class,
                    d.class
                ));
            }
        }
    }
    for f in &r.t.refusals {
        r.refused_class(f)?;
    }
    for m in &r.t.mappings {
        let class = r
            .class(target, &m.made)
            .ok_or_else(|| format!("{} defines no class {}", target_name(r), m.made))?;
        for s in &m.sources {
            r.source_class_in(&s.class, s.model.as_deref())?;
        }
        let attrs = r.attrs(target, class);
        for i in &m.items {
            if !attrs.iter().any(|a| a.name == i.field) {
                return Err(format!(
                    "Make {} from {}: {} has no attribute \"{}\"",
                    m.made,
                    m.sources[0].class,
                    m.made,
                    words(&i.field)
                ));
            }
            if m.items.iter().filter(|j| j.field == i.field).count() > 1 {
                return Err(format!(
                    "Make {}: \"{}\" is set twice",
                    m.made,
                    words(&i.field)
                ));
            }
        }
        for a in attrs {
            if !m.items.iter().any(|i| i.field == a.name) {
                return Err(format!(
                    "Make {} from {}: \"{}\" is not set",
                    m.made,
                    m.sources[0].class,
                    words(&a.name)
                ));
            }
        }
    }
    let mut terms: Vec<&Term> = r.t.derived.iter().map(|d| &d.value).collect();
    terms.extend(
        r.t.mappings
            .iter()
            .flat_map(|m| m.items.iter().map(|i| &i.value)),
    );
    terms.extend(r.t.mappings.iter().filter_map(|m| m.condition.as_ref()));
    while let Some(t) = terms.pop() {
        if let Term::Instance { made, fields, .. } = t {
            check_instance(r, made, fields)?;
        }
        terms.extend(t.children());
    }
    Ok(())
}

/// The target metamodel, in an error.
fn target_name<'r>(r: &'r Run<'_>) -> &'r str {
    r.t.target.as_deref().unwrap_or("the target")
}

/// An instance names a class of the target that is not abstract, and gives
/// each of its attributes once, in the class's order.
fn check_instance(r: &Run<'_>, made: &str, fields: &[String]) -> Result<(), String> {
    let target = r.models.len() - 1;
    let class = r
        .class(target, made)
        .ok_or_else(|| format!("{} defines no class {made}", target_name(r)))?;
    if class.r#abstract {
        return Err(format!("{made} is abstract: name one of its kinds"));
    }
    let want: Vec<&str> = r
        .attrs(target, class)
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    let got: Vec<&str> = fields.iter().map(String::as_str).collect();
    if got != want {
        let w: Vec<String> = want.iter().map(|f| words(f)).collect();
        return Err(format!(
            "{} {made} with …: give {}, in this order",
            if made.starts_with(['A', 'E', 'I', 'O', 'U']) {
                "an"
            } else {
                "a"
            },
            w.join(", ")
        ));
    }
    Ok(())
}
