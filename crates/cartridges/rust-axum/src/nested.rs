//! Objects contained once in a stored object (`- settings: Settings`): a
//! nested struct, stored as a JSON document in its owner's row (`jsonb`).
//! An object of one of several kinds (`- elevation: Elevation`, an abstract
//! class) is an enum tagged with `kind` (`#[serde(tag = "kind")]`), one
//! variant per concrete kind: `{"kind": "ListedElevation", "heights": [..]}`,
//! the shape every cartridge gives it.

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::contained::{self, TAG};
use qed_cartridge_api::rust;
use qed_model::ir::{AttrKind, Model, PrimType, TypeRef};
use qed_model::psm::SqlType;

use crate::domain::{View, unsupported};

/// The classes of the JSON columns of the stored classes.
pub fn roots<'a>(view: &View<'a>) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for c in &view.classes {
        for f in &c.fields {
            if f.column.r#type != SqlType::Jsonb {
                continue;
            }
            if let Some(t) = f.attr.and_then(contained::contained)
                && !out.contains(&t)
            {
                out.push(t);
            }
        }
    }
    out
}

/// The Rust type of a JSON column's class.
pub fn type_name(model: &Model, target: &str) -> String {
    contained::class(model, target).map_or_else(|| rust::pascal(target), |c| rust::pascal(&c.name))
}

/// The nested structs and the tagged enums, each after those it holds.
pub fn types(view: &View<'_>) -> Result<String, CartridgeError> {
    let model = view.model;
    let roots = roots(view);
    if roots.is_empty() {
        return Ok(String::new());
    }
    let held = contained::ordered(model, &roots).map_err(|(id, why)| unsupported(&id, why))?;
    let unions = contained::unions(model, &held);
    let mut s = String::new();
    let mut written: Vec<&str> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for c in &held {
        s.push_str(&doc(c.description.as_deref()));
        let attrs = contained::attributes(model, c);
        let shown: Vec<(String, bool)> = attrs
            .iter()
            .map(|a| {
                let ident = rust::ident(&qed_model::naming::snake(&a.name));
                (ident, a.sensitivity.is_some())
            })
            .collect();
        let shown: Vec<(&str, bool)> = shown.iter().map(|(n, m)| (n.as_str(), *m)).collect();
        let printed = crate::domain::debug(&rust::pascal(&c.name), &shown);
        s.push_str(if printed.is_empty() {
            "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\n"
        } else {
            "#[derive(Clone, PartialEq, Serialize, Deserialize)]\n"
        });
        s.push_str("#[serde(deny_unknown_fields)]\n");
        if attrs.is_empty() {
            s.push_str(&format!("pub struct {} {{}}\n\n", rust::pascal(&c.name)));
        } else {
            s.push_str(&format!("pub struct {} {{\n", rust::pascal(&c.name)));
            for a in attrs {
                if a.kind == AttrKind::Ref {
                    return Err(unsupported(
                        &a.id,
                        "a reference inside an object contained once is not stored yet",
                    ));
                }
                if rust::ident(&qed_model::naming::snake(&a.name)) == TAG
                    && contained::union(model, &c.id)
                {
                    return Err(unsupported(
                        &a.id,
                        "an attribute named `kind` would hide the key naming the kind of the object",
                    ));
                }
                let base = match &a.r#type {
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    } => "i64".to_string(),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Bool,
                    } => "bool".to_string(),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    } => "String".to_string(),
                    TypeRef::ClassTypeRef { target } => type_name(model, target),
                    _ => {
                        return Err(unsupported(
                            &a.id,
                            "inside an object contained once, services store integers, truth values, texts and contained objects yet: not decimals, times or enumerations",
                        ));
                    }
                };
                let ty = match (a.multiplicity.lower, a.multiplicity.upper) {
                    (_, Some(1)) if a.multiplicity.lower == 0 => rust::optional(&base),
                    (_, Some(1)) => base,
                    _ => rust::list_of(&base),
                };
                s.push_str(&doc_at(a.description.as_deref(), 4));
                if a.multiplicity.upper != Some(1) || a.multiplicity.lower == 0 {
                    s.push_str("    #[serde(default)]\n");
                }
                s.push_str(&format!(
                    "    pub {}: {ty},\n",
                    rust::ident(&qed_model::naming::snake(&a.name))
                ));
            }
            s.push_str("}\n");
            s.push_str(&printed);
            s.push('\n');
        }
        written.push(&c.id);
        for u in &unions {
            let kinds = contained::concrete(model, &u.id);
            if done.contains(&u.id.as_str())
                || !kinds.iter().all(|k| written.contains(&k.id.as_str()))
            {
                continue;
            }
            done.push(&u.id);
            if !u.r#abstract {
                return Err(unsupported(
                    &u.id,
                    "a class with kinds that has objects of its own is not stored as JSON yet: make it abstract (`is abstract`)",
                ));
            }
            s.push_str(&doc(u.description.as_deref()));
            s.push_str(&format!(
                "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\n#[serde(tag = \"{TAG}\")]\npub enum {} {{\n",
                rust::pascal(&u.name)
            ));
            for k in kinds {
                let n = rust::pascal(&k.name);
                s.push_str(&format!("    {n}({n}),\n"));
            }
            s.push_str("}\n\n");
        }
    }
    Ok(format!("\n{}", s.trim_end_matches('\n')).replace("\n\n\n", "\n\n") + "\n")
}

fn doc(text: Option<&str>) -> String {
    doc_at(text, 0)
}

fn doc_at(text: Option<&str>, indent: usize) -> String {
    text.map(|t| qed_cartridge_api::doc::rust(t, &" ".repeat(indent)))
        .unwrap_or_default()
}

/// `ToSql` and `FromSql` of a JSON column's type: its JSON document.
pub const JSON_SQL: &str = r#"
impl ToSql for NAME {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        Json(self).to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        <Json<Self> as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

impl<'a> FromSql<'a> for NAME {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        Ok(<Json<Self> as FromSql>::from_sql(ty, raw)?.0)
    }

    fn accepts(ty: &Type) -> bool {
        <Json<Self> as FromSql>::accepts(ty)
    }
}
"#;
