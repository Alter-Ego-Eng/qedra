//! Objects a tool takes or gives: a pydantic model per class (`models.py`),
//! its fields typed and bounded as parameters are, an object contained in
//! it (`- settings: Settings`) a nested model. An object of one of several
//! kinds (an abstract class, `- elevation: Elevation`) is a discriminated
//! union: each kind's model has a `kind` field naming it, and the union is
//! `Annotated[AutoElevation | ListedElevation, Field(discriminator="kind")]`.
//! The contract (`contract.py`) checks every field of an object again, as
//! it checks a parameter.

use std::fmt::Write as _;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_cartridge_api::contained::{self, TAG};
use qed_cartridge_api::python_layout::{self as layout, doc, lit};
use qed_model::ir::{AttrKind, Model, Parameter};

use crate::{Kind, Server, Tool, Value, one_line, py_name, value};

/// A class whose objects tools take or give.
pub(crate) struct Object {
    /// The class's name, its pydantic model's.
    pub class: String,
    /// The constant of its contract in `tools.py` (`SETTINGS`).
    pub constant: String,
    pub description: Option<String>,
    /// Whether it is a kind of a union: its model names it under `kind`.
    pub tagged: bool,
    /// Every attribute, its ancestors' first.
    pub fields: Vec<Value>,
    /// The fields naming its owner when it belongs to one of two (`A Load
    /// belongs to a Floor or a Wall.`): the owners' ends, each holding the
    /// owner's identifier, exactly one set.
    pub owners: Vec<String>,
}

/// The constant of a class's contract.
pub(crate) fn constant(class: &str) -> String {
    py_name(class).to_uppercase()
}

/// The classes the tools' parameters and results hold, a class after those
/// it holds, and the unions among them.
#[allow(clippy::type_complexity)]
pub(crate) fn objects(
    model: &Model,
    tools: &[Tool],
) -> Result<(Vec<Object>, Vec<(String, Vec<String>)>), CartridgeError> {
    let roots: Vec<&str> = model
        .operations
        .iter()
        .filter(|op| tools.iter().any(|t| t.operation == op.name))
        .flat_map(|op| op.params.iter().chain([&op.result]))
        .filter_map(|p| match &p.r#type {
            qed_model::ir::TypeRef::ClassTypeRef { target } => Some(target.as_str()),
            _ => None,
        })
        .collect();
    let held = contained::ordered(model, &roots).map_err(|(id, why)| unsupported(&id, why))?;
    let unions = contained::unions(model, &held);
    for u in &unions {
        if !u.r#abstract {
            return Err(unsupported(
                &u.id,
                "a class with kinds that has objects of its own is not served yet: make it abstract (`is abstract`)",
            ));
        }
    }
    let mut out = Vec::new();
    for c in &held {
        let tagged = unions
            .iter()
            .any(|u| contained::chain(model, c).iter().any(|k| k.id == u.id));
        let mut fields = Vec::new();
        for a in contained::attributes(model, c) {
            if a.kind == AttrKind::Ref {
                return Err(unsupported(
                    &a.id,
                    "a reference is not served by tools: give the object, or its identifier",
                ));
            }
            if tagged && py_name(&a.name) == TAG {
                return Err(unsupported(
                    &a.id,
                    "an attribute named `kind` would hide the field naming the kind of the object",
                ));
            }
            let list = a.multiplicity.upper != Some(1);
            if list && a.multiplicity.upper.is_none() {
                return Err(unsupported(
                    &a.id,
                    "a list a tool takes or gives needs a maximum: write `list of at most N …`",
                ));
            }
            let p = Parameter {
                default_length: a.default_length,
                named_kind: a.named_kind.clone(),
                sensitivity: a.sensitivity.clone(),
                name: a.name.clone(),
                r#type: a.r#type.clone(),
                range: a.range.clone(),
                length: a.length,
                capacity: if list { a.multiplicity.upper } else { None },
                unit: a.unit.clone(),
                decimals: a.decimals,
                minimum_length: a.minimum_length,
                fewest: (list && a.multiplicity.lower > 0).then_some(a.multiplicity.lower),
                format: a.format.clone(),
            };
            let mut v = value(model, &a.id, &p)?;
            v.optional = !list && a.multiplicity.lower == 0;
            fields.push(v);
        }
        let owners = owner_ends(model, c);
        if let Some(o) = owners.iter().find(|o| fields.iter().any(|f| &f.name == *o)) {
            return Err(unsupported(
                &c.id,
                format!("the end `{o}` to an owner has the name of an attribute"),
            ));
        }
        out.push(Object {
            class: c.name.clone(),
            constant: constant(&c.name),
            description: c.description.as_deref().map(one_line),
            tagged,
            fields,
            owners,
        });
    }
    let unions = unions
        .iter()
        .map(|u| {
            let kinds = contained::concrete(model, &u.id)
                .iter()
                .map(|k| k.name.clone())
                .collect();
            (u.name.clone(), kinds)
        })
        .collect();
    Ok((out, unions))
}

/// The ends at the owners of a class whose objects belong to one of two
/// (`- floor: optional Floor`), as fields.
fn owner_ends(model: &Model, c: &qed_model::ir::Class) -> Vec<String> {
    qed_model::owners::ends(model, c)
        .iter()
        .map(|e| py_name(&e.name))
        .collect()
}

/// `models.py`: the pydantic models, each after those it holds, and each
/// union after its kinds.
pub(crate) fn models(s: &Server) -> String {
    let body = models_body(s);
    let mut out = doc(
        &format!(
            "The objects the tools of the model {} take and give, as pydantic models.\n\n{}",
            s.model,
            crate::python::HEADER
        ),
        "",
    );
    out.push('\n');
    let times = crate::python::times(s.objects.iter().flat_map(|o| &o.fields));
    if !times.is_empty() {
        let _ = writeln!(out, "from datetime import {}", times.join(", "));
    }
    let used = |names: &[&str]| -> Vec<String> {
        names
            .iter()
            .filter(|n| body.contains(**n))
            .map(|n| n.trim_end_matches(['[', '(']).to_string())
            .collect()
    };
    let typing = used(&["Annotated[", "Literal["]);
    if !typing.is_empty() {
        let _ = writeln!(out, "from typing import {}", typing.join(", "));
    }
    if !times.is_empty() || !typing.is_empty() {
        out.push('\n');
    }
    out.push_str(&layout::import_from(
        "pydantic",
        &used(&["BaseModel", "ConfigDict(", "Field(", "model_validator("]),
    ));
    out + &body
}

/// The models module after its imports.
fn models_body(s: &Server) -> String {
    let mut out = String::new();
    let mut written: Vec<&str> = Vec::new();
    let mut unions: Vec<&str> = Vec::new();
    for o in &s.objects {
        let _ = write!(out, "\n\nclass {}(BaseModel):\n", o.class);
        let text = o
            .description
            .clone()
            .unwrap_or_else(|| format!("A {}.", o.class));
        out.push_str(&doc(&text, "    "));
        out.push('\n');
        // An error on an object that holds personal data does not repeat it.
        out.push_str(if o.fields.iter().any(|f| f.marked) {
            "    model_config = ConfigDict(extra=\"forbid\", hide_input_in_errors=True)\n"
        } else {
            "    model_config = ConfigDict(extra=\"forbid\")\n"
        });
        if o.tagged || !o.fields.is_empty() || !o.owners.is_empty() {
            out.push('\n');
        }
        if o.tagged {
            let _ = writeln!(out, "    {TAG}: Literal[{0}] = {0}", lit(&o.class));
        }
        for f in &o.fields {
            let default = f.optional.then_some("None");
            let ty = crate::python::annotation(f);
            out.push_str(&layout::field("    ", &f.name, ty, default));
        }
        if !o.owners.is_empty() {
            owners(o, &mut out);
        }
        written.push(&o.class);
        for (name, kinds) in &s.unions {
            if unions.contains(&name.as_str())
                || !kinds.iter().all(|k| written.contains(&k.as_str()))
            {
                continue;
            }
            unions.push(name);
            let tag = layout::keyword("discriminator", lit(TAG));
            let union = layout::subscript(
                "Annotated",
                vec![kinds.join(" | ").into(), layout::call("Field", vec![tag])],
            );
            out.push_str("\n\n");
            out.push_str(&layout::statement("", &format!("{name} = "), &union));
        }
    }
    out
}

/// Exactly one owner, named by its identifier.
fn owners(o: &Object, out: &mut String) {
    for w in &o.owners {
        let _ = writeln!(
            out,
            "    {w}: str | None = Field(default=None, min_length=1)"
        );
    }
    let _ = write!(
        out,
        "\n    @model_validator(mode=\"after\")\n    def _one_owner(self) -> \"{}\":\n",
        o.class
    );
    let given = o.owners.iter().map(|w| format!("self.{w}").into());
    out.push_str(&layout::statement(
        "        ",
        "owners = ",
        &layout::list(given.collect()),
    ));
    out.push_str("        if sum(owner is not None for owner in owners) != 1:\n");
    let message = format!(
        "{} {} belongs to exactly one {}",
        qed_model::naming::article(&o.class, false),
        o.class,
        o.owners.join(" or ")
    );
    let error = layout::call("ValueError", vec![layout::text(&message)]);
    out.push_str(&layout::statement("            ", "raise ", &error));
    out.push_str("        return self\n");
}

/// The Python type an object is annotated with.
pub(crate) fn type_of(v: &Value) -> String {
    v.object.clone().unwrap_or_else(|| "dict".into())
}

/// Whether a value is an object (a model or a union).
pub(crate) fn is_object(v: &Value) -> bool {
    matches!(v.kind, Kind::Object | Kind::Union)
}
