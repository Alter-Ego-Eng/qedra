//! Spelling of types, identifiers, documentation and catalogues in the
//! generated Rust and Lean.

use super::*;
use qed_cartridge_api::structure::{self, Base, Choice, Field, Shape};
use qed_cartridge_api::targets::{self, Target, ValueKind};

/// The encoder of an attribute's value; `rec`: the union being defined,
/// whose own values use its function (its instance does not exist yet).
pub(crate) fn lean_enc(a: &Field, rec: Option<&str>) -> String {
    let base = structure::base(targets::lean(), a);
    let f = match rec {
        Some(r) if r == base => format!("{r}.toJsonImpl"),
        _ => "toJson".to_string(),
    };
    match a.shape {
        Shape::Many => format!("(Json.ofArray {f})"),
        Shape::Optional => format!("(Json.ofOption {f})"),
        Shape::Single => f,
    }
}

pub(crate) fn lean_dec(a: &Field, rec: Option<&str>) -> String {
    let base = structure::base(targets::lean(), a);
    let f = match rec {
        Some(r) if r == base => format!("{r}.fromJsonImpl"),
        _ => "fromJson?".to_string(),
    };
    match a.shape {
        Shape::Many => format!("(Json.toArray {f})"),
        Shape::Optional => format!("(Json.toOption {f})"),
        Shape::Single => f,
    }
}

/// Every value of an enumeration, its name and its description, so that a
/// model listing things (the rules of `model/self/diagnostics.tuml`) is
/// read as data: `ALL`, `name`, `description`.
pub(crate) fn rust_catalogue(e: &Choice) -> String {
    // One value per line, whatever rustfmt would choose for the width.
    let mut s = format!(
        "\nimpl {} {{\n    /// Every value, in the order of the model.\n    #[rustfmt::skip]\n    pub const ALL: [Self; {}] = [\n",
        e.name,
        e.values.len()
    );
    for l in &e.values {
        s.push_str(&format!("        Self::{},\n", l.name));
    }
    s.push_str("    ];\n");
    s.push_str("\n    /// The value's name in the model.\n    pub fn name(&self) -> &'static str {\n        match self {\n");
    for l in &e.values {
        s.push_str(&format!(
            "            Self::{} => \"{}\",\n",
            l.name, l.name
        ));
    }
    s.push_str("        }\n    }\n\n    /// The value's description in the model (empty if it has none).\n    pub fn description(&self) -> &'static str {\n        match self {\n");
    for l in &e.values {
        let text = format!("{:?}", l.description.as_deref().unwrap_or(""));
        let arm = format!("            Self::{} => {text},", l.name);
        // rustfmt (style 2024) puts an arm longer than 100 columns in a block.
        if arm.chars().count() > 100 {
            s.push_str(&format!(
                "            Self::{} => {{\n                {text}\n            }}\n",
                l.name
            ));
        } else {
            s.push_str(&arm);
            s.push('\n');
        }
    }
    s.push_str("        }\n    }\n}\n");
    s
}

/// The Lean counterpart of [`rust_catalogue`]: `all`, `name`, `description`.
pub(crate) fn lean_catalogue(e: &Choice) -> String {
    let n = &e.name;
    let mut s = format!(
        "\n/-- Every value, in the order of the model. -/\ndef {n}.all : _root_.List {n} :=\n  ["
    );
    let values: Vec<String> = e
        .values
        .iter()
        .map(|l| format!(".{}", lean_ident(&l.name)))
        .collect();
    s.push_str(&values.join(", "));
    s.push_str(&format!(
        "]\n\n/-- The value's name in the model. -/\ndef {n}.name : {n} → _root_.String\n"
    ));
    for l in &e.values {
        s.push_str(&format!("  | .{} => \"{}\"\n", lean_ident(&l.name), l.name));
    }
    s.push_str(&format!(
        "\n/-- The value's description in the model (empty if it has none). -/\ndef {n}.description : {n} → _root_.String\n"
    ));
    for l in &e.values {
        s.push_str(&format!(
            "  | .{} => {}\n",
            lean_ident(&l.name),
            lean_string(l.description.as_deref().unwrap_or(""))
        ));
    }
    s
}

/// A Lean string literal.
pub(crate) fn lean_string(t: &str) -> String {
    let mut s = String::from("\"");
    for c in t.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

pub(crate) fn rust_doc(text: &Option<String>, indent: &str) -> String {
    text.as_deref()
        .map(|t| qed_cartridge_api::doc::rust(t, indent))
        .unwrap_or_default()
}

/// A Lean name, escaped (`«class»`) if it is a reserved word of
/// `model/targets/lean.tuml`. JSON keys stay the plain name.
pub(crate) fn lean_ident(name: &str) -> String {
    qed_cartridge_api::targets::escape(qed_cartridge_api::targets::lean(), name)
}

pub(crate) fn lean_doc(text: &Option<String>, indent: &str) -> String {
    text.as_deref()
        .map(|t| qed_cartridge_api::doc::lean(t, indent))
        .unwrap_or_default()
}

/// The target whose types a generated file is written in.
fn target(rust: bool) -> &'static Target {
    if rust {
        targets::rust()
    } else {
        targets::lean()
    }
}

/// The kind of value of a primitive type.
fn prim_kind(p: &PrimType) -> ValueKind {
    match p {
        PrimType::Bool => ValueKind::TruthValues,
        PrimType::Int => ValueKind::Integers,
        PrimType::Decimal => ValueKind::Decimals,
        PrimType::String => ValueKind::Texts,
        PrimType::Id => ValueKind::Identifiers,
        PrimType::Moment => ValueKind::Moments,
        PrimType::Date => ValueKind::Dates,
    }
}

/// A primitive type, as the Rust (`rust`) or Lean target spells it.
pub(crate) fn prim_type(p: &PrimType, rust: bool) -> String {
    targets::spell(target(rust), prim_kind(p), "")
}

/// A list of `held`, as the Rust (`rust`) or Lean target spells it.
pub(crate) fn list_of(held: &str, rust: bool) -> String {
    targets::spell(target(rust), ValueKind::Lists, held)
}

/// The type of a rule's parameter (`with source (Model)`, step 28c).
pub(crate) fn param_type(t: &TypeRef, rust: bool) -> String {
    match t {
        TypeRef::PrimTypeRef { prim } => prim_type(prim, rust),
        TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => target.clone(),
    }
}

pub(crate) fn base_type(a: &Attribute, rust: bool) -> String {
    let kind = if a.kind == AttrKind::Ref {
        ValueKind::Identifiers
    } else {
        match &a.r#type {
            TypeRef::PrimTypeRef { prim } => prim_kind(prim),
            TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => {
                return target.clone();
            }
        }
    };
    targets::spell(target(rust), kind, "")
}

/// A list of the union being defined (`args: list of Expr` in `Expr`).
pub(crate) fn is_self_list(f: &Field, union: &str) -> bool {
    f.shape == Shape::Many && holds_named(f, union)
}

/// Whether a field holds values of the named enumeration or class.
pub(crate) fn holds_named(f: &Field, name: &str) -> bool {
    f.base == Base::Named && f.named.as_deref() == Some(name)
}

pub(crate) fn lean_type(f: &Field) -> String {
    structure::field_type(targets::lean(), f)
}

/// `an Expr`, `a Value`: the class name with its article, for documentation.
pub(crate) fn article_name(name: &str) -> String {
    let an = name.starts_with(['A', 'E', 'I', 'O', 'U']);
    format!("{} {name}", if an { "an" } else { "a" })
}
