//! A transformation written in qed compiled to Rust (step 56a): the
//! values of the interpreter (`qed_transform`), but over the metamodels'
//! own Rust types instead of JSON. An object of a source is a reference
//! into the input (`O::Class(&Class)`), an object made is the target's own
//! value (`M::Block(Block)`), and reading an attribute is a `match` the
//! compiler writes for each name, never a search. Variables are Rust
//! variables, mappings and derived attributes Rust functions; the choice
//! of a mapping by the class of its first source, the joins of texts and
//! lists, the conversions of what is stored are those of the interpreter,
//! through `qed_model::transformed`.
//!
//! What it does not compile yet (an object made in place, a refusal of
//! the target) is refused by name.

mod terms;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_model::ir::{Class, Model};
use qed_model::structure::{Base, Field, Record, Shape, Structure};
use qed_model::transformation::{Term, Transformation};
use qed_model::tuml::transformation::variable;

/// One side of the transformation: a source or the target metamodel.
struct Side<'m> {
    /// The Rust module of its types (`src`, `dst`).
    module: &'static str,
    model: &'m Model,
    records: BTreeMap<String, Record>,
    /// The union each kind is a variant of.
    union_of: BTreeMap<String, String>,
    choices: BTreeSet<String>,
}

impl<'m> Side<'m> {
    fn new(module: &'static str, model: &'m Model, st: Structure) -> Self {
        let mut s = Side {
            module,
            model,
            records: BTreeMap::new(),
            union_of: BTreeMap::new(),
            choices: st.choices.iter().map(|c| c.name.clone()).collect(),
        };
        for r in st.records {
            for v in &r.variants {
                s.union_of.insert(v.name.clone(), r.name.clone());
            }
            s.records.insert(r.name.clone(), r);
        }
        s
    }

    fn class(&self, name: &str) -> Option<&'m Class> {
        self.model.classes.iter().find(|c| c.name == name)
    }

    /// A class and every class it is a kind of, nearest first.
    fn ancestors(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut c = self.class(name);
        while let Some(x) = c {
            if out.contains(&x.name) {
                break;
            }
            out.push(x.name.clone());
            c = x
                .superclass
                .as_ref()
                .and_then(|s| self.model.classes.iter().find(|y| &y.id == s));
        }
        out
    }

    /// The record that holds an object of `class`, and the kind when it is
    /// a variant of a union.
    fn holder<'x>(&'x self, class: &'x str) -> Option<(&'x Record, Option<&'x str>)> {
        if let Some(u) = self.union_of.get(class) {
            return Some((&self.records[u], Some(class)));
        }
        self.records.get(class).map(|r| (r, None))
    }

    /// Every class an object can be at run time: a struct, or a kind of a
    /// union, with the pattern that matches it in `O` or `M` and its
    /// fields.
    fn members(&self, wrapper: &str) -> Vec<(String, String, &[Field])> {
        let m = self.module;
        let mut out = Vec::new();
        for r in self.records.values() {
            if r.union {
                for k in &r.variants {
                    let pat = if k.fields.is_empty() {
                        format!("{wrapper}::{}({m}::{}::{})", r.name, r.name, k.name)
                    } else {
                        format!(
                            "{wrapper}::{}({m}::{}::{} {{ .. }})",
                            r.name, r.name, k.name
                        )
                    };
                    out.push((k.name.clone(), pat, k.fields.as_slice()));
                }
            } else {
                out.push((
                    r.name.clone(),
                    format!("{wrapper}::{}(_)", r.name),
                    r.fields.as_slice(),
                ));
            }
        }
        out
    }

    /// Whether a field holds objects (that `within` walks).
    fn holds_objects(&self, f: &Field) -> bool {
        f.base == Base::Named
            && f.named
                .as_deref()
                .is_some_and(|n| !self.choices.contains(n) && self.holder(n).is_some())
    }

    /// The value of one element of a field, `x` a reference to it, as a
    /// value of the interpreter; `owned` for an object made, whose texts
    /// are copied.
    fn value(&self, f: &Field, x: &str, owned: bool) -> String {
        match f.base {
            Base::TruthValue => format!("Val::Bool(*{x})"),
            Base::Integer => format!("Val::Int(*{x})"),
            Base::DecimalNumber | Base::TextValue | Base::IdentifierValue => {
                if owned {
                    format!("Val::Text(Cow::Owned({x}.clone()))")
                } else {
                    format!("Val::Text(Cow::Borrowed({x}.as_str()))")
                }
            }
            Base::Named => {
                let n = f.named.as_deref().unwrap_or_default();
                if self.choices.contains(n) {
                    return format!("Val::Text(Cow::Borrowed({x}.name()))");
                }
                let r = self.union_of.get(n).map_or(n, String::as_str);
                let deref = if f.boxed { "&**" } else { "" };
                if owned {
                    format!("Val::Made(Box::new(M::{r}(({deref}{x}).clone())))")
                } else {
                    format!("Val::Obj(O::{r}({deref}{x}))")
                }
            }
        }
    }

    /// A field read as a value of the interpreter: `x` a reference to the
    /// field.
    fn field_value(&self, f: &Field, x: &str, owned: bool) -> String {
        match f.shape {
            Shape::Single => self.value(f, x, owned),
            Shape::Optional => format!(
                "match {x} {{ Some(y) => {}, None => Val::Null }}",
                self.value(f, "y", owned)
            ),
            Shape::Many => format!(
                "Val::List({x}.iter().map(|y| {}).collect())",
                self.value(f, "y", owned)
            ),
        }
    }
}

/// The compiler of one transformation.
struct Compiler<'t, 'm> {
    t: &'t Transformation,
    src: Side<'m>,
    dst: Side<'m>,
    /// The names of attributes read (`nav_NAME` functions).
    navs: BTreeSet<String>,
    /// The `Make`s, by what they make, their label and how many sources.
    makes: BTreeMap<(String, Option<String>, usize), usize>,
    /// The enumerations of the target stored by a mapping.
    enums: BTreeSet<String>,
    /// The classes looked up by id.
    fresh: usize,
}

fn rust_var(name: &str) -> String {
    format!("v_{}", snake(name))
}

fn ident(name: &str) -> String {
    rust_ident(&snake(name))
}

impl<'t, 'm> Compiler<'t, 'm> {
    fn name(&mut self, stem: &str) -> String {
        self.fresh += 1;
        format!("{stem}{}", self.fresh)
    }

    /// Whether the class `name` is declared alike in a source and in the
    /// target: an object of it is copied as it is.
    fn shared(&self, name: &str) -> bool {
        match (self.src.class(name), self.dst.class(name)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    fn header(&self, source: &str) -> String {
        let mut s = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The transformation `{}` compiled to Rust (step 56a).\n\n",
            self.t.name
        );
        s += "#![allow(clippy::all, unused_parens, unused_braces, unused_variables, unused_mut, unreachable_patterns, dead_code, non_snake_case)]\n\n";
        s += "use std::borrow::Cow;\nuse std::collections::HashMap;\n\n";
        s += "use crate::transformation::Naming;\nuse crate::transformed::{self as rt, Val};\n";
        let _ = writeln!(
            s,
            "use crate::{} as src;\nuse crate::{} as dst;\n",
            module_of(self.src.model),
            module_of(self.dst.model)
        );
        s
    }

    /// The objects of the source and of the target, what class each is,
    /// and the classes each is a kind of.
    fn objects(&self) -> String {
        let mut s = String::from(
            "/// An object of the source, as a reference into the input.\n#[derive(Debug, Clone, PartialEq)]\npub enum O<'a> {\n",
        );
        for r in self.src.records.values() {
            let _ = writeln!(s, "    {}(&'a src::{}),", r.name, r.name);
        }
        s += "}\n\n/// An object made.\n#[derive(Debug, Clone, PartialEq)]\npub enum M {\n";
        for r in self.dst.records.values() {
            let _ = writeln!(s, "    {}(dst::{}),", r.name, r.name);
        }
        s += "}\n\ntype V<'a> = Val<'a, O<'a>, M>;\ntype R<'a> = Result<V<'a>, String>;\n\n";
        for (side, wrapper, f) in [(&self.src, "O", "class_of"), (&self.dst, "M", "made_class")] {
            let _ = writeln!(
                s,
                "fn {f}(o: &{wrapper}) -> &'static str {{\n    match o {{"
            );
            for (name, pat, _) in side.members(wrapper) {
                let _ = writeln!(s, "        {pat} => {name:?},");
            }
            s += "    }\n}\n\n";
        }
        for (side, f) in [(&self.src, "src_ancestors"), (&self.dst, "dst_ancestors")] {
            let _ = writeln!(
                s,
                "fn {f}(class: &str) -> &'static [&'static str] {{\n    match class {{"
            );
            for c in &side.model.classes {
                let a: Vec<String> = side
                    .ancestors(&c.name)
                    .iter()
                    .map(|x| format!("{x:?}"))
                    .collect();
                let _ = writeln!(s, "        {:?} => &[{}],", c.name, a.join(", "));
            }
            s += "        _ => &[],\n    }\n}\n\n";
        }
        s += "fn src_distance(class: &str, of: &str) -> Option<usize> {\n    src_ancestors(class).iter().position(|x| *x == of)\n}\n\n";
        s += "fn src_is_a(class: &str, of: &str) -> bool {\n    src_ancestors(class).contains(&of)\n}\n\n";
        s += "fn dst_is_a(class: &str, of: &str) -> bool {\n    dst_ancestors(class).contains(&of)\n}\n\n";
        s
    }

    /// Every object within a value, and the id and name of each.
    fn walks(&self) -> String {
        let mut s = String::from(
            "/// Every object within a value, at any depth, each before its parts.\nfn within<'a>(v: &V<'a>, out: &mut Vec<O<'a>>) {\n    match v {\n        Val::List(items) => items.iter().for_each(|i| within(i, out)),\n        Val::Obj(o) => within_o(o.clone(), out),\n        _ => {}\n    }\n}\n\nfn within_o<'a>(o: O<'a>, out: &mut Vec<O<'a>>) {\n    out.push(o.clone());\n    match o {\n",
        );
        for (kind, pat, fields) in self.src.members("O") {
            let parts: Vec<&Field> = fields
                .iter()
                .filter(|f| self.src.holds_objects(f))
                .collect();
            if parts.is_empty() {
                continue;
            }
            let names: Vec<String> = parts.iter().map(|f| ident(&f.name)).collect();
            let bind = bind_pattern(&self.src, &kind, &pat, &names);
            let mut body = String::new();
            for f in parts {
                let x = ident(&f.name);
                let one = |y: &str| {
                    let n = f.named.as_deref().unwrap_or_default();
                    let r = self.src.union_of.get(n).map_or(n, String::as_str);
                    let deref = if f.boxed { "&**" } else { "" };
                    format!("within_o(O::{r}({deref}{y}), out)")
                };
                let _ = write!(
                    body,
                    "{} ",
                    match f.shape {
                        Shape::Single => format!("{};", one(&x)),
                        Shape::Optional => format!("if let Some(y) = {x} {{ {} }}", one("y")),
                        Shape::Many => format!("for y in {x} {{ {} }}", one("y")),
                    }
                );
            }
            let _ = writeln!(s, "        {bind} => {{ {body}}}");
        }
        s += "        _ => {}\n    }\n}\n\n";
        for (attr, f) in [("id", "id_of"), ("name", "name_of")] {
            let _ = writeln!(
                s,
                "fn {f}<'a>(o: &O<'a>) -> Option<&'a str> {{\n    match *o {{"
            );
            for (kind, pat, fields) in self.src.members("O") {
                let Some(fd) = fields.iter().find(|x| x.name == attr) else {
                    continue;
                };
                if !matches!(
                    fd.base,
                    Base::TextValue | Base::IdentifierValue | Base::DecimalNumber
                ) {
                    continue;
                }
                let x = ident(attr);
                let bind = bind_pattern(&self.src, &kind, &pat, std::slice::from_ref(&x));
                let value = match fd.shape {
                    Shape::Single => format!("Some({x}.as_str())"),
                    Shape::Optional => format!("{x}.as_deref()"),
                    Shape::Many => continue,
                };
                let _ = writeln!(s, "        {bind} => {value},");
            }
            s += "        _ => None,\n    }\n}\n\n";
        }
        s += "fn class_words(class: &str) -> &'static str {\n    match class {\n";
        for c in &self.src.model.classes {
            let _ = writeln!(
                s,
                "        {:?} => {:?},",
                c.name,
                qed_model::naming::words(&variable(&c.name))
            );
        }
        s += "        _ => \"object\",\n    }\n}\n\n";
        s
    }

    /// `nav_NAME`: the attribute `NAME` of an object, of each object of a
    /// list (lists flattened, nothing left out), or the derived attribute
    /// of that name.
    fn navs(&mut self) -> Result<String, String> {
        let mut s = String::new();
        for name in self.navs.clone() {
            let field = ident(&name);
            let f = snake(&name);
            let _ = write!(
                s,
                "    fn nav_{f}(&self, v: V<'a>) -> R<'a> {{\n        match v {{\n            Val::List(items) => {{\n                let mut out = Vec::new();\n                for i in items {{\n                    match self.nav_{f}(i)? {{\n                        Val::List(xs) => out.extend(xs),\n                        Val::Null => {{}}\n                        x => out.push(x),\n                    }}\n                }}\n                Ok(Val::List(out))\n            }}\n            Val::Obj(o) => match o {{\n"
            );
            for (kind, pat, fields) in self.src.members("O") {
                if let Some(f) = fields.iter().find(|f| f.name == name) {
                    let bind = bind_pattern(&self.src, &kind, &pat, std::slice::from_ref(&field));
                    let _ = writeln!(
                        s,
                        "                {bind} => Ok({}),",
                        self.src.field_value(f, &field, false)
                    );
                }
            }
            // Derived attributes of that name, in the order of the
            // transformation: the first whose class the object is.
            s += "                o => {\n                    let c = class_of(&o);\n";
            for (k, d) in self.t.derived.iter().enumerate() {
                if d.name == name {
                    let _ = writeln!(
                        s,
                        "                    if src_is_a(c, {:?}) {{ return self.derived_{k}(Val::Obj(o)); }}",
                        d.class
                    );
                }
            }
            let _ = write!(
                s,
                "                    Err(format!(\"a {{c}} has no \\\"{}\\\"\"))\n                }}\n            }},\n            Val::Made(m) => match &*m {{\n",
                qed_model::naming::words(&name)
            );
            for (kind, pat, fields) in self.dst.members("M") {
                if let Some(f) = fields.iter().find(|f| f.name == name) {
                    let bind = bind_pattern(&self.dst, &kind, &pat, std::slice::from_ref(&field));
                    let _ = writeln!(
                        s,
                        "                {bind} => Ok({}),",
                        self.dst.field_value(f, &field, true)
                    );
                }
            }
            let _ = write!(
                s,
                "                _ => Err(format!(\"a {{}} has no \\\"{}\\\"\", made_class(&m))),\n            }},\n            other => Err(format!(\"\\\"the {} of\\\" needs an object, found {{}}\", other.shape())),\n        }}\n    }}\n\n",
                qed_model::naming::words(&name),
                qed_model::naming::words(&name)
            );
        }
        Ok(s)
    }
}

/// The module of a metamodel's types in `qed_model`.
fn module_of(model: &Model) -> String {
    match model.name.as_str() {
        "Qed" => "ir".into(),
        n => n.to_ascii_lowercase(),
    }
}

/// A pattern of `members` binding the fields `names` of the object.
fn bind_pattern(side: &Side, kind: &str, pat: &str, names: &[String]) -> String {
    let fields = names.join(", ");
    if let Some(u) = side.union_of.get(kind) {
        let wrapper = pat.split("::").next().unwrap_or_default();
        format!(
            "{wrapper}::{u}({}::{u}::{kind} {{ {fields}, .. }})",
            side.module
        )
    } else {
        let wrapper = pat.split("::").next().unwrap_or_default();
        format!(
            "{wrapper}::{kind}({}::{kind} {{ {fields}, .. }})",
            side.module
        )
    }
}

/// The Rust compiled from `t`, which makes `target` from `source`.
pub fn compile(
    t: &Transformation,
    source: &Model,
    target: &Model,
    path: &str,
) -> Result<String, CartridgeError> {
    let st = |m: &Model| qed_cartridge_api::structure::structure(m);
    let mut c = Compiler {
        t,
        src: Side::new("src", source, st(source)?),
        dst: Side::new("dst", target, st(target)?),
        navs: BTreeSet::new(),
        makes: BTreeMap::new(),
        enums: BTreeSet::new(),
        fresh: 0,
    };
    c.program(path)
        .map_err(|e| CartridgeError::Transformation(format!("{}: {e}", t.name)))
}

/// qed's language: the sentences `model/transformations/tuml.tuml` makes
/// of a model.
pub fn tuml() -> Result<String, CartridgeError> {
    let t = qed_model::tuml::transformation::parse(include_str!(
        "../../../../model/transformations/tuml.tuml"
    ))
    .map_err(|e| CartridgeError::Transformation(e.to_string()))?;
    compile(
        &t,
        qed_model::metamodels::qed(),
        qed_model::metamodels::sentences(),
        "model/transformations/tuml.tuml",
    )
}

/// Whether a term, or a part of it, is of a kind the compiler refuses.
fn refused(t: &Term) -> Option<&'static str> {
    match t {
        Term::Instance { .. } => Some("an object made in place"),
        Term::Each { class: Some(_), .. } => Some("the objects of a class within another"),
        _ => None,
    }
}
