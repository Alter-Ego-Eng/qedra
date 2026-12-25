//! Objects contained once in a document (`- settings: Settings`, `- pin:
//! optional PinPoint`): a map field of the document that holds them, never a
//! document of their own. A contained object whose class is abstract (`-
//! elevation: Elevation`, with kinds) is a map with a `kind` key naming its
//! kind (`{"kind": "ListedElevation", "heights": [...]}`): a tagged map.
//! Every write checks them field by field, as it checks the document's own.

use std::collections::BTreeSet;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_model::ir::{AttrKind, Class, Model, TypeRef};

use crate::{Field, Kind, Value, attribute, initial, py_name};

/// A class whose objects are contained once in others: a Python dataclass
/// and the contract of its map (`Part` in `contract.py`).
pub(crate) struct Part {
    /// The class's name in the model and in Python (`Settings`).
    pub class: String,
    /// The constant of its contract in `model.py` (`SETTINGS`).
    pub shape: String,
    pub description: Option<String>,
    /// The class it is a kind of, when that class is contained too.
    pub superclass: Option<String>,
    pub r#abstract: bool,
    /// Its own fields, then (in `fields`) its ancestors' first.
    pub own: Vec<Field>,
    /// Every field of an object of the class, its ancestors' first.
    pub fields: Vec<Field>,
}

/// The classes contained once in another, their kinds and what they contain
/// in turn, in the order their constants are written: a part after the parts
/// it holds.
pub(crate) fn parts(model: &Model) -> Result<Vec<Part>, CartridgeError> {
    let class = |id: &str| model.classes.iter().find(|c| c.id == id);
    // Classes contained once, then everything below or inside them.
    let mut ids: Vec<String> = Vec::new();
    let mut work: Vec<String> = Vec::new();
    for c in &model.classes {
        for a in &c.attrs {
            if let (AttrKind::Value, TypeRef::ClassTypeRef { target }) = (&a.kind, &a.r#type)
                && a.multiplicity.upper == Some(1)
            {
                work.push(target.clone());
            }
        }
    }
    while let Some(id) = work.pop() {
        if ids.contains(&id) {
            continue;
        }
        let Some(c) = class(&id) else { continue };
        ids.push(id.clone());
        for k in model
            .classes
            .iter()
            .filter(|k| k.superclass.as_deref() == Some(&id))
        {
            work.push(k.id.clone());
        }
        for a in chain(model, c).iter().flat_map(|c| &c.attrs) {
            if let (AttrKind::Value, TypeRef::ClassTypeRef { target }) = (&a.kind, &a.r#type) {
                if a.multiplicity.upper != Some(1) {
                    return Err(unsupported(
                        &a.id,
                        "a list of objects inside a contained object is not stored yet: contain the list in the document's class",
                    ));
                }
                work.push(target.clone());
            }
        }
    }
    // The superclasses of kinds contained once are contained too.
    for id in ids.clone() {
        let mut at = class(&id).and_then(|c| c.superclass.clone());
        while let Some(s) = at {
            if !ids.contains(&s) {
                ids.push(s.clone());
            }
            at = class(&s).and_then(|c| c.superclass.clone());
        }
    }
    // Model order, then a part after what it holds.
    let mut ordered: Vec<&Class> = Vec::new();
    let mut placed = BTreeSet::new();
    let pending: Vec<&Class> = model
        .classes
        .iter()
        .filter(|c| ids.contains(&c.id))
        .collect();
    while ordered.len() < pending.len() {
        let before = ordered.len();
        for c in &pending {
            if placed.contains(&c.id) {
                continue;
            }
            let ready = needs(model, c)
                .iter()
                .all(|n| placed.contains(n) || n == &c.id);
            if ready && !needs(model, c).contains(&c.id) {
                placed.insert(c.id.clone());
                ordered.push(c);
            }
        }
        if ordered.len() == before {
            let c = pending
                .iter()
                .find(|c| !placed.contains(&c.id))
                .expect("one left");
            return Err(unsupported(
                &c.id,
                "a contained object holds, directly or through others, an object of its own class: a map cannot be nested without end",
            ));
        }
    }
    let mut out = Vec::new();
    for c in ordered {
        let field = |a: &qed_model::ir::Attribute| -> Result<Field, CartridgeError> {
            if a.kind == AttrKind::Ref {
                return Err(unsupported(
                    &a.id,
                    "a reference inside a contained object is not stored yet",
                ));
            }
            Ok(Field {
                id: a.id.clone(),
                value: value(model, a)?,
                initial: initial(model, a)?,
                reference: None,
            })
        };
        let own = c.attrs.iter().map(field).collect::<Result<Vec<_>, _>>()?;
        let fields = chain(model, c)
            .iter()
            .flat_map(|k| &k.attrs)
            .map(field)
            .collect::<Result<Vec<_>, _>>()?;
        if fields.iter().any(|f| f.value.name == "kind") && is_kind(model, c) {
            return Err(unsupported(
                &c.id,
                "an attribute named `kind` would hide the key that names the kind of the map",
            ));
        }
        out.push(Part {
            class: c.name.clone(),
            shape: py_name(&c.name).to_uppercase(),
            description: c.description.clone(),
            superclass: c.superclass.clone(),
            r#abstract: c.r#abstract,
            own,
            fields,
        });
    }
    Ok(out)
}

/// The class and its ancestors, the root first.
fn chain<'a>(model: &'a Model, c: &'a Class) -> Vec<&'a Class> {
    let mut out = vec![c];
    let mut at = c.superclass.as_deref();
    while let Some(s) = at {
        let Some(k) = model.classes.iter().find(|k| k.id == s) else {
            break;
        };
        out.push(k);
        at = k.superclass.as_deref();
    }
    out.reverse();
    out
}

/// Whether the class is or has a kind: its map carries a `kind` key.
fn is_kind(model: &Model, c: &Class) -> bool {
    c.superclass.is_some()
        || c.r#abstract
        || model
            .classes
            .iter()
            .any(|k| k.superclass.as_deref() == Some(&c.id))
}

/// The concrete classes an object held as `target` may be: itself, or its
/// concrete kinds.
pub(crate) fn concrete(model: &Model, target: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in &model.classes {
        let mut at = Some(c.id.as_str());
        let mut below = false;
        while let Some(s) = at {
            if s == target {
                below = true;
                break;
            }
            at = model
                .classes
                .iter()
                .find(|k| k.id == s)
                .and_then(|k| k.superclass.as_deref());
        }
        if below && !c.r#abstract {
            out.push(c.id.clone());
        }
    }
    out
}

/// The classes the constants of a part name: the classes its fields hold.
fn needs(model: &Model, c: &Class) -> Vec<String> {
    let mut out = Vec::new();
    for a in chain(model, c).iter().flat_map(|k| &k.attrs) {
        if let (AttrKind::Value, TypeRef::ClassTypeRef { target }) = (&a.kind, &a.r#type) {
            out.extend(concrete(model, target));
        }
    }
    out
}

/// The contract of an attribute, a contained object's included.
pub(crate) fn value(model: &Model, a: &qed_model::ir::Attribute) -> Result<Value, CartridgeError> {
    let (AttrKind::Value, TypeRef::ClassTypeRef { target }) = (&a.kind, &a.r#type) else {
        return attribute(model, a);
    };
    let kinds = concrete(model, target);
    if kinds.is_empty() {
        return Err(unsupported(
            &a.id,
            format!("{target} has no kind that is not abstract: no object can be stored"),
        ));
    }
    let name = |id: &String| {
        model
            .classes
            .iter()
            .find(|c| &c.id == id)
            .map_or_else(|| id.clone(), |c| c.name.clone())
    };
    let target_class = model.classes.iter().find(|c| &c.id == target);
    let tagged = qed_cartridge_api::contained::union(model, target);
    let mut v = Value::plain(
        py_name(&a.name),
        if tagged { Kind::Union } else { Kind::Object },
    );
    v.optional = a.multiplicity.lower == 0;
    v.target = Some(target_class.map_or_else(|| target.clone(), |c| c.name.clone()));
    v.parts = kinds
        .iter()
        .map(|k| py_name(&name(k)).to_uppercase())
        .collect();
    Ok(v)
}

/// The dataclasses of the contained objects and the contracts of their
/// maps, in `model.py`: a class after the class it is a kind of, a
/// contract after the contracts it names.
pub(crate) fn python(s: &crate::Schema) -> String {
    use crate::layout::{self, keyword};
    use crate::python::{doc, lit, py_type, value};
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut written: Vec<&str> = Vec::new();
    while written.len() < s.parts.len() {
        for p in &s.parts {
            let above = p
                .superclass
                .as_deref()
                .and_then(|sup| s.parts.iter().find(|q| q.class == sup || q.shape == sup));
            if written.contains(&p.class.as_str())
                || above.is_some_and(|a| !written.contains(&a.class.as_str()))
            {
                continue;
            }
            written.push(&p.class);
            out.push_str("\n\n@dataclass(frozen=True, kw_only=True)\n");
            match above {
                Some(a) => {
                    let _ = writeln!(out, "class {}({}):", p.class, a.class);
                }
                None => {
                    let _ = writeln!(out, "class {}:", p.class);
                }
            }
            let what = if p.r#abstract {
                "Never stored as such: an object is one of its kinds, stored with the name of its kind (`kind`)."
            } else if above.is_some() {
                "Stored in the map of the object that contains it, with its name as `kind`."
            } else {
                "Stored as a map in the document of the object that contains it."
            };
            let text = format!(
                "{}\n\n{what}",
                p.description
                    .as_deref()
                    .map(crate::one_line)
                    .unwrap_or_else(|| format!("A {}.", p.class))
            );
            out.push_str(&doc(&text, "    "));
            if !p.own.is_empty() {
                out.push('\n');
            }
            for f in &p.own {
                let default = match (&f.initial, f.value.list, f.value.optional) {
                    (Some(init), _, _) => format!(" = {init}"),
                    (None, true, _) => " = ()".into(),
                    (None, false, true) => " = None".into(),
                    _ => String::new(),
                };
                let _ = writeln!(out, "    {}: {}{default}", f.value.name, py_type(&f.value));
            }
        }
    }
    for p in s.parts.iter().filter(|p| !p.r#abstract) {
        let part = layout::call(
            "Part",
            vec![
                keyword("name", lit(&p.class)),
                keyword("cls", p.class.clone()),
                keyword(
                    "fields",
                    layout::tuple(p.fields.iter().map(|f| value(&f.value)).collect()),
                ),
            ],
        );
        out.push_str("\n\n");
        out.push_str(&layout::statement("", &format!("{} = ", p.shape), &part));
    }
    out
}
