//! Objects contained once in another (`- settings: Settings`, `- pin:
//! optional PinPoint`) and objects of one of several kinds (`- elevation:
//! Elevation`, an abstract class with kinds): what the cartridges that
//! store or carry them as nested values share. Each writes a contained
//! object as a nested value (a map, a nested model, a nested struct) and an
//! object of several kinds as a value naming its kind under `kind` (a
//! tagged union), the same shape on every target.

use qed_model::ir::{AttrKind, Attribute, Class, Model, TypeRef};

/// The key naming the kind of a tagged value (`{"kind": "ListedElevation",
/// …}`).
pub const TAG: &str = "kind";

/// The class an attribute contains by value, if it does (`- settings:
/// Settings`, `- parts: list of Part`).
pub fn contained(a: &Attribute) -> Option<&str> {
    match (&a.kind, &a.r#type) {
        (AttrKind::Value, TypeRef::ClassTypeRef { target }) => Some(target),
        _ => None,
    }
}

/// The class an attribute contains once (at most one object), if it does.
pub fn contained_once(a: &Attribute) -> Option<&str> {
    contained(a).filter(|_| a.multiplicity.upper == Some(1))
}

/// The class of an id.
pub fn class<'a>(model: &'a Model, id: &str) -> Option<&'a Class> {
    model.classes.iter().find(|c| c.id == id)
}

/// The class and its ancestors, the root first.
pub fn chain<'a>(model: &'a Model, c: &'a Class) -> Vec<&'a Class> {
    let mut out = vec![c];
    let mut at = c.superclass.as_deref();
    while let Some(s) = at {
        let Some(k) = class(model, s) else { break };
        if out.iter().any(|o| o.id == k.id) {
            break;
        }
        out.push(k);
        at = k.superclass.as_deref();
    }
    out.reverse();
    out
}

/// Every attribute of an object of the class, its ancestors' first.
pub fn attributes<'a>(model: &'a Model, c: &'a Class) -> Vec<&'a Attribute> {
    chain(model, c).into_iter().flat_map(|k| &k.attrs).collect()
}

/// Whether an object held as `target` may be of several classes (it is
/// abstract, or has kinds): held as a tagged value, naming its kind.
pub fn union(model: &Model, target: &str) -> bool {
    let k = concrete(model, target);
    !(k.len() == 1 && k[0].id == target)
}

/// The concrete classes an object held as `target` may be: itself unless
/// abstract, and its concrete kinds, in the model's order.
pub fn concrete<'a>(model: &'a Model, target: &str) -> Vec<&'a Class> {
    model
        .classes
        .iter()
        .filter(|c| !c.r#abstract && chain(model, c).iter().any(|k| k.id == target))
        .collect()
}

/// The classes held by value, directly or not, from `roots` (each with its
/// concrete kinds), in an order where a class comes after every class its
/// attributes hold: the order in which nested types can be written. Err:
/// a class that holds, directly or not, an object of its own class (the
/// element and the reason).
pub fn ordered<'a>(model: &'a Model, roots: &[&str]) -> Result<Vec<&'a Class>, (String, String)> {
    let mut found: Vec<&Class> = Vec::new();
    let mut work: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
    while let Some(id) = work.pop() {
        for c in concrete(model, &id) {
            if found.iter().any(|f| f.id == c.id) {
                continue;
            }
            found.push(c);
            for a in attributes(model, c) {
                if let Some(t) = contained(a) {
                    work.push(t.to_string());
                }
            }
        }
    }
    found.sort_by_key(|c| model.classes.iter().position(|k| k.id == c.id));
    let needs = |c: &Class| -> Vec<String> {
        attributes(model, c)
            .into_iter()
            .filter_map(contained)
            .flat_map(|t| concrete(model, t))
            .map(|k| k.id.clone())
            .collect()
    };
    let mut out: Vec<&Class> = Vec::new();
    while out.len() < found.len() {
        let before = out.len();
        for c in &found {
            if out.iter().any(|o| o.id == c.id) {
                continue;
            }
            if needs(c)
                .iter()
                .all(|n| n != &c.id && out.iter().any(|o| &o.id == n))
            {
                out.push(c);
            }
        }
        if out.len() == before {
            let c = found
                .iter()
                .find(|c| !out.iter().any(|o| o.id == c.id))
                .expect("one is left");
            return Err((
                c.id.clone(),
                "the class holds, directly or through others, an object of its own class: a nested value cannot nest without end".into(),
            ));
        }
    }
    Ok(out)
}

/// The classes among the ancestors of those held (themselves included)
/// whose objects may be of several classes: each is a union of its
/// concrete kinds. In the model's order.
pub fn unions<'a>(model: &'a Model, held: &[&'a Class]) -> Vec<&'a Class> {
    model
        .classes
        .iter()
        .filter(|u| union(model, &u.id))
        .filter(|u| {
            held.iter()
                .any(|h| chain(model, h).iter().any(|k| k.id == u.id))
        })
        .collect()
}
