//! The domain module of the service (`src/model.rs`): one struct per class,
//! its rules and its life cycle, generated from the domain model and laid out
//! as its table in the platform model. Pure Rust: no database, no HTTP.

use std::collections::BTreeSet;

use qed_cartridge_api::rust::{self, Scope, Ty};
use qed_cartridge_api::rust_layout::{self, Doc};
use qed_cartridge_api::{CartridgeError, doc};
use qed_model::ir::{
    AttrKind, Attribute, Class, Expr, Invariant, Model, Parameter, PrimType, Range, StateMachine,
    Transition, TypeRef,
};
use qed_model::psm::{Column, Platform, SqlType, Table};
use qed_model::target::ValueKind;

use crate::layout::{self, CALL, pad};

mod functions;
mod links;
mod methods;
pub use links::*;
use methods::*;

pub fn unsupported(element: &str, reason: impl Into<String>) -> CartridgeError {
    CartridgeError::Unsupported {
        element: element.to_string(),
        reason: reason.into(),
    }
}

/// What a field stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    Key,
    State,
    Plain,
}

pub struct Field<'a> {
    pub column: &'a Column,
    pub ident: String,
    /// The Rust type, `Option<..>` when the column is nullable.
    pub ty: String,
    pub role: Role,
    /// The attribute it stores, when it stores one.
    pub attr: Option<&'a Attribute>,
}

pub struct Event<'a> {
    pub name: String,
    pub method: String,
    pub params: &'a [Parameter],
    pub transitions: Vec<&'a Transition>,
}

pub struct ClassView<'a> {
    pub class: &'a Class,
    pub table: &'a Table,
    /// Rust type name.
    pub name: String,
    /// Prefix of the store and handler functions: the table name.
    pub var: String,
    pub fields: Vec<Field<'a>>,
    pub machine: Option<(&'a StateMachine, String)>,
    pub rules: Vec<&'a Invariant>,
    pub events: Vec<Event<'a>>,
}

impl ClassView<'_> {
    pub fn state_field(&self) -> Option<&Field<'_>> {
        self.fields.iter().find(|f| f.role == Role::State)
    }
    /// Fields a client sets: all but the key and the state.
    pub fn editable(&self) -> impl Iterator<Item = &Field<'_>> {
        self.fields.iter().filter(|f| f.role == Role::Plain)
    }
    pub fn new_name(&self) -> String {
        format!("New{}", self.name)
    }
    pub fn changes_name(&self) -> String {
        format!("{}Changes", self.name)
    }
    pub fn params_name(&self, e: &Event<'_>) -> String {
        format!("{}{}", self.name, rust::pascal(&e.name))
    }
}

/// An enumeration to generate: a model enumeration or the states of a
/// machine.
pub struct EnumView {
    pub name: String,
    pub description: Option<String>,
    /// (variant, stored text, description)
    pub variants: Vec<(String, String, Option<String>)>,
    /// Stored in a column (needs its text form both ways).
    pub stored: bool,
}

pub struct View<'a> {
    pub model: &'a Model,
    pub platform: &'a Platform,
    pub classes: Vec<ClassView<'a>>,
    pub enums: Vec<EnumView>,
}

fn class_chain<'a>(model: &'a Model, class: &'a Class) -> Vec<&'a Class> {
    let mut chain = vec![class];
    let mut current = class;
    while let Some(sup) = &current.superclass {
        match model.classes.iter().find(|c| &c.id == sup) {
            Some(c) if !chain.iter().any(|x| x.id == c.id) => {
                chain.push(c);
                current = c;
            }
            _ => break,
        }
    }
    chain
}

fn enum_name(model: &Model, id: &str) -> Option<String> {
    model
        .enums
        .iter()
        .find(|e| e.id == id)
        .map(|e| rust::pascal(&e.name))
}

/// The Rust type of a value of a model type.
pub fn prim_type(model: &Model, t: &TypeRef) -> Option<(String, Ty)> {
    match t {
        TypeRef::PrimTypeRef { prim } => Some(match prim {
            PrimType::Bool => (rust::value_type(ValueKind::TruthValues), Ty::Bool),
            PrimType::Int => (rust::value_type(ValueKind::Integers), Ty::Int),
            PrimType::Decimal => (rust::value_type(ValueKind::Decimals), Ty::Decimal),
            // Services store identifiers as text (a `TEXT` column).
            PrimType::String | PrimType::Id => (rust::value_type(ValueKind::Texts), Ty::Text),
            // `chrono`'s types, as the Rust target spells them.
            PrimType::Moment => (rust::value_type(ValueKind::Moments), Ty::Moment),
            PrimType::Date => (rust::value_type(ValueKind::Dates), Ty::Date),
        }),
        TypeRef::EnumTypeRef { target } => {
            enum_name(model, target).map(|n| (n, Ty::Enum(target.clone())))
        }
        TypeRef::ClassTypeRef { .. } => None,
    }
}

/// Whether the service holds times: moments or dates (`chrono`).
pub fn holds_times(view: &View) -> bool {
    times_use(view).is_some()
}

/// `use chrono::{DateTime, NaiveDate, Utc};`: the names of `chrono` the
/// types of times the service holds use, as the Rust target spells them.
fn times_use(view: &View) -> Option<String> {
    let mut names = Vec::new();
    for kind in [ValueKind::Moments, ValueKind::Dates] {
        let ty = rust::value_type(kind);
        if view.any_type(&ty) {
            names.extend(
                ty.split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .map(String::from),
            );
        }
    }
    names.sort();
    names.dedup();
    match names.len() {
        0 => None,
        1 => Some(format!("use chrono::{};", names[0])),
        _ => Some(format!("use chrono::{{{}}};", names.join(", "))),
    }
}

/// The Rust type of a column: the Rust target's types of values, and the
/// `uuid` crate's key type.
fn sql_rust(t: &SqlType) -> String {
    let kind = match t {
        SqlType::Uuid => return "Uuid".to_string(),
        SqlType::Text => ValueKind::Texts,
        SqlType::BigInt => ValueKind::Integers,
        SqlType::Numeric => ValueKind::Decimals,
        SqlType::Boolean => ValueKind::TruthValues,
        SqlType::Timestamp => ValueKind::Moments,
        SqlType::Date => ValueKind::Dates,
        SqlType::Jsonb => return "serde_json::Value".to_string(),
    };
    rust::value_type(kind)
}

impl<'a> View<'a> {
    pub fn new(model: &'a Model, platform: &'a Platform) -> Result<View<'a>, CartridgeError> {
        let mut classes = Vec::new();
        let mut stored_enums = BTreeSet::new();
        let mut used_enums = BTreeSet::new();
        let mut machines = Vec::new();
        for table in &platform.database.tables {
            let Some(class) = model.classes.iter().find(|c| c.id == table.source) else {
                continue;
            };
            let chain = class_chain(model, class);
            let attrs: Vec<&Attribute> = chain.iter().flat_map(|c| c.attrs.iter()).collect();
            let machine = chain.iter().find_map(|c| c.statemachine.as_ref());
            let rules: Vec<&Invariant> = chain
                .iter()
                .rev()
                .flat_map(|c| c.invariants.iter())
                .collect();
            let name = rust::pascal(&class.name);
            let state_enum = machine.map(|m| format!("{name}{}", rust::pascal(&m.name)));
            let mut fields = Vec::new();
            for column in &table.columns {
                let attr = column
                    .source
                    .as_ref()
                    .and_then(|s| attrs.iter().copied().find(|a| &a.id == s));
                let is_state = machine.is_some_and(|m| column.source.as_ref() == Some(&m.id));
                let (role, base) = if column.primary_key && column.name == "id" {
                    (Role::Key, "Uuid".to_string())
                } else if is_state {
                    (Role::State, state_enum.clone().unwrap())
                } else {
                    let base = match attr {
                        Some(a) if a.kind == AttrKind::Value => match &a.r#type {
                            TypeRef::EnumTypeRef { target } => {
                                stored_enums.insert(target.clone());
                                enum_name(model, target).unwrap_or_default()
                            }
                            TypeRef::ClassTypeRef { target } => {
                                crate::nested::type_name(model, target)
                            }
                            _ => sql_rust(&column.r#type),
                        },
                        _ => sql_rust(&column.r#type),
                    };
                    (Role::Plain, base)
                };
                // A bounded list: a `Vec`, whose size the rules check.
                let base = if column.max_elements.is_some() {
                    rust::list_of(&base)
                } else {
                    base
                };
                let ty = if column.nullable {
                    rust::optional(&base)
                } else {
                    base
                };
                fields.push(Field {
                    column,
                    ident: rust::ident(&column.name),
                    ty,
                    role,
                    attr,
                });
            }
            let mut events: Vec<Event<'a>> = Vec::new();
            if let Some(m) = machine {
                for t in &m.transitions {
                    match events.iter_mut().find(|e| e.name == t.event.name) {
                        Some(e) if e.params != t.event.params.as_slice() => {
                            return Err(unsupported(
                                &t.id,
                                format!(
                                    "the event `{}` has other parameters (or ranges) in another transition",
                                    e.name
                                ),
                            ));
                        }
                        Some(e) => e.transitions.push(t),
                        None => events.push(Event {
                            name: t.event.name.clone(),
                            method: rust::ident(&rust::snake(&t.event.name)),
                            params: &t.event.params,
                            transitions: vec![t],
                        }),
                    }
                }
                for e in &events {
                    if ["new", "apply", "violations"].contains(&e.method.as_str()) {
                        return Err(unsupported(
                            &m.id,
                            format!(
                                "the event `{}` has the name of a generated method; rename it",
                                e.name
                            ),
                        ));
                    }
                    for p in e.params {
                        if let TypeRef::EnumTypeRef { target } = &p.r#type {
                            used_enums.insert(target.clone());
                        }
                    }
                }
                machines.push((m, state_enum.clone().unwrap()));
            }
            classes.push(ClassView {
                class,
                table,
                name,
                var: table.name.clone(),
                fields,
                machine: machine.map(|m| (m, state_enum.unwrap())),
                rules,
                events,
            });
        }
        let mut enums = Vec::new();
        for e in &model.enums {
            let stored = stored_enums.contains(&e.id);
            if !stored && !used_enums.contains(&e.id) {
                continue;
            }
            enums.push(EnumView {
                name: rust::pascal(&e.name),
                description: e.description.clone(),
                variants: e
                    .literals
                    .iter()
                    .map(|l| (rust::pascal(&l.name), l.name.clone(), l.description.clone()))
                    .collect(),
                stored,
            });
        }
        for (m, name) in machines {
            enums.push(EnumView {
                name,
                description: Some(
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of the life cycle `{}`.", m.name)),
                ),
                variants: m
                    .states
                    .iter()
                    .map(|s| (rust::pascal(&s.name), s.name.clone(), s.description.clone()))
                    .collect(),
                stored: true,
            });
        }
        Ok(View {
            model,
            platform,
            classes,
            enums,
        })
    }

    pub fn any_type(&self, name: &str) -> bool {
        self.classes.iter().any(|c| {
            c.fields.iter().any(|f| f.ty.contains(name))
                || c.events.iter().any(|e| {
                    e.params
                        .iter()
                        .any(|p| prim_type(self.model, &p.r#type).is_some_and(|(t, _)| t == name))
                })
        }) || self.model.queries.iter().any(|q| {
            q.params
                .iter()
                .any(|p| prim_type(self.model, &p.r#type).is_some_and(|(t, _)| t == name))
        })
    }
}

/// Names in guards, effects and rules of one class.
pub(crate) struct ClassScope<'v, 'a> {
    pub view: &'v View<'a>,
    pub class: &'v ClassView<'a>,
    pub params: &'a [Parameter],
    /// The objects the event reads values of (step 28d).
    pub links: &'v [Link],
}

impl Scope for ClassScope<'_, '_> {
    fn attr(&self, id: &str) -> Option<(String, Ty)> {
        let f = self
            .class
            .fields
            .iter()
            .find(|f| f.attr.is_some_and(|a| a.id == id))?;
        let a = f.attr?;
        if f.column.nullable || a.kind != AttrKind::Value || f.column.max_elements.is_some() {
            return None;
        }
        let (_, ty) = prim_type(self.view.model, &a.r#type)?;
        Some((format!("self.{}", f.ident), ty))
    }
    fn list(&self, id: &str) -> Option<(String, Ty)> {
        // The objects of an end holding a list: the argument the handler
        // loaded (step 28d).
        if let Some(end) = id.strip_prefix("@@") {
            let link = self
                .links
                .iter()
                .find(|l| l.list && l.path.first().is_some_and(|p| p == end))?;
            return Some((link.var.clone(), Ty::Object));
        }
        let f = self
            .class
            .fields
            .iter()
            .find(|f| f.attr.is_some_and(|a| a.id == id))?;
        f.column.max_elements?;
        let (_, ty) = prim_type(self.view.model, &f.attr?.r#type)?;
        Some((format!("self.{}", f.ident), ty))
    }
    fn param(&self, name: &str) -> Option<(String, Ty)> {
        // A value of an object reached through associations: a field of
        // the argument the handler loaded.
        // An attribute of an object of such a list, named in a quantifier:
        // a field of the closure's borrowed element.
        if let Some((var, attr)) = name.strip_prefix('^').and_then(|n| n.split_once('/')) {
            let f = self
                .view
                .classes
                .iter()
                .flat_map(|v| &v.fields)
                .find(|f| f.attr.is_some_and(|a| a.id == attr))?;
            let a = f.attr?;
            if f.column.nullable || a.kind != AttrKind::Value || f.column.max_elements.is_some() {
                return None;
            }
            let (_, ty) = prim_type(self.view.model, &a.r#type)?;
            return Some((
                format!("{}.{}", rust::ident(&rust::snake(var)), f.ident),
                ty,
            ));
        }
        if let Some((path, attr)) = qed_cartridge_api::procedure::parse_linked_input(name) {
            // An object that may be missing is read only in a comparison
            // or a presence test (`optional`).
            let link = self
                .links
                .iter()
                .find(|l| !l.list && !l.optional && l.path == path)?;
            let target = self.view.classes.iter().find(|v| v.name == link.ty)?;
            let f = target
                .fields
                .iter()
                .find(|f| f.attr.is_some_and(|a| a.id == attr))?;
            let a = f.attr?;
            if f.column.nullable || a.kind != AttrKind::Value || f.column.max_elements.is_some() {
                return None;
            }
            let (_, ty) = prim_type(self.view.model, &a.r#type)?;
            return Some((format!("{}.{}", link.var, f.ident), ty));
        }
        let p = self.params.iter().find(|p| p.name == name)?;
        let (_, ty) = prim_type(self.view.model, &p.r#type)?;
        Some((rust::ident(&rust::snake(name)), ty))
    }
    fn literal(&self, id: &str) -> Option<(String, String)> {
        let e = self
            .view
            .model
            .enums
            .iter()
            .find(|e| e.literals.iter().any(|l| l.id == id))?;
        let l = e.literals.iter().find(|l| l.id == id)?;
        Some((
            format!("{}::{}", rust::pascal(&e.name), rust::pascal(&l.name)),
            e.id.clone(),
        ))
    }
    fn call(&self, id: &str) -> Option<(String, Ty)> {
        functions::function(self.view.model, id)
    }
    fn optional(&self, input: &str) -> Option<rust::Optional> {
        // Not `Copy`: texts and enumerations are compared borrowed.
        let by_ref = |ty: &Ty| matches!(ty, Ty::Text | Ty::Enum(_));
        // A stored single value that may be absent, and its type.
        let value = |f: &Field<'_>| {
            let a = f.attr?;
            if a.kind != AttrKind::Value || f.column.max_elements.is_some() {
                return None;
            }
            prim_type(self.view.model, &a.r#type).map(|(_, ty)| ty)
        };
        let field_of = |class: &str, attr: &str| {
            self.view
                .classes
                .iter()
                .find(|v| v.name == class)?
                .fields
                .iter()
                .find(|f| f.attr.is_some_and(|a| a.id == attr))
        };
        // The object itself (`the assignee is present`).
        if let Some(path) = input.strip_prefix('@').filter(|p| !p.contains('/')) {
            let path: Vec<String> = path.split('>').map(str::to_string).collect();
            let link = self
                .links
                .iter()
                .find(|l| !l.list && l.optional && l.path == path)?;
            return Some(rust::Optional {
                option: link.var.clone(),
                by_ref: false,
                field: None,
                through: None,
                ty: Ty::Object,
            });
        }
        // A value of another object: the object may be missing, or the
        // value, not both.
        if let Some((path, attr)) = qed_cartridge_api::procedure::parse_linked_input(input) {
            let link = self.links.iter().find(|l| !l.list && l.path == path)?;
            let f = field_of(&link.ty, &attr)?;
            let ty = value(f)?;
            return match (link.optional, f.column.nullable) {
                (true, false) => Some(rust::Optional {
                    option: link.var.clone(),
                    by_ref: false,
                    field: Some(f.ident.clone()),
                    through: None,
                    ty,
                }),
                (false, true) => Some(rust::Optional {
                    option: format!("{}.{}", link.var, f.ident),
                    by_ref: by_ref(&ty),
                    field: None,
                    through: None,
                    ty,
                }),
                // Both: a value that is `Copy`, read through the object.
                (true, true) if !by_ref(&ty) => Some(rust::Optional {
                    option: link.var.clone(),
                    by_ref: false,
                    field: None,
                    through: Some(f.ident.clone()),
                    ty,
                }),
                _ => None,
            };
        }
        // An attribute of the object that may be absent.
        let f = self
            .class
            .fields
            .iter()
            .find(|f| f.attr.is_some_and(|a| a.id == input))?;
        if !f.column.nullable {
            return None;
        }
        let ty = value(f)?;
        Some(rust::Optional {
            option: format!("self.{}", f.ident),
            by_ref: by_ref(&ty),
            field: None,
            through: None,
            ty,
        })
    }
}

/// `(0..=1200)`, the Rust form of a range; a decimal's bounds are
/// `Decimal`s, exact (`Decimal::new(5, 2)` is 0.05).
pub(crate) fn range_expr(r: &Range, ty: &TypeRef) -> String {
    if matches!(
        ty,
        TypeRef::PrimTypeRef {
            prim: PrimType::Decimal
        }
    ) {
        let k = r.decimals.unwrap_or(0);
        format!(
            "(Decimal::new({}, {k})..=Decimal::new({}, {k}))",
            r.min, r.max
        )
    } else {
        format!("({}..={})", r.min, r.max)
    }
}

/// The condition that a value lies outside a range: `!(0..=1200).contains(
/// REFERENCE)`, or, when a decimal's range excludes a bound or has one
/// only, comparisons of the `value` with its bounds (`x <= Decimal::new(0,
/// 0) || x > Decimal::new(1, 0)`, `x < Decimal::new(0, 0)`).
pub(crate) fn outside(r: &Range, ty: &TypeRef, reference: &str, value: &str) -> Doc {
    if !r.min_excluded && !r.max_excluded && r.unbounded.is_none() {
        let range = Doc::atom(range_expr(r, ty));
        return Doc::wrap(
            "!",
            range.method("contains", vec![Doc::atom(reference)]),
            "",
        );
    }
    let k = r.decimals.unwrap_or(0);
    let bound = |n: i64| {
        Doc::call(
            "Decimal::new",
            vec![Doc::atom(n.to_string()), Doc::atom(k.to_string())],
        )
    };
    let low = if r.min_excluded { "<=" } else { "<" };
    let high = if r.max_excluded { ">=" } else { ">" };
    let low = Doc::binary(low, Doc::atom(value), bound(r.min));
    let high = Doc::binary(high, Doc::atom(value), bound(r.max));
    match (r.has_min(), r.has_max()) {
        (true, false) => low,
        (false, true) => high,
        _ => Doc::binary("||", low, high),
    }
}

/// The message of a value outside its range, the range as the model
/// writes it (`from negative 40 to 85`, `greater than 0 and at most 1`).
pub(crate) fn range_message(name: &str, r: &Range) -> String {
    format!("the {} must be {}", tuml_words(name), r.text(None))
}

/// IR name back to model words: `alarmCount` becomes `alarm count`.
pub(crate) fn tuml_words(name: &str) -> String {
    qed_model::naming::words(name)
}

/// The initial value of a field, as Rust, and whether building it calls a
/// function (then it is built lazily).
fn initial_value(
    view: &View<'_>,
    c: &ClassView<'_>,
    f: &Field<'_>,
) -> Result<Option<(String, bool)>, CartridgeError> {
    let Some(attr) = f.attr else { return Ok(None) };
    let Some(e) = &attr.initial else {
        return Ok(None);
    };
    let scope = ClassScope {
        links: &[],
        view,
        class: c,
        params: &[],
    };
    let (mut value, ty) = rust::expr(&attr.id, e, &scope)?;
    let (_, target) = prim_type(view.model, &attr.r#type)
        .ok_or_else(|| unsupported(&attr.id, "only values have initial values"))?;
    let mut call = matches!(ty, Ty::Decimal | Ty::Text);
    if target == Ty::Decimal && ty == Ty::Int {
        value = format!("Decimal::from({value})");
        call = true;
    }
    if ty == Ty::Text {
        value = format!("{value}.to_string()");
    }
    if f.column.nullable {
        value = format!("Some({value})");
    }
    Ok(Some((value, call)))
}

fn uses_param(e: &Expr, name: &str) -> bool {
    qed_model::expr::uses_param(e, name)
}

fn header(view: &View<'_>) -> String {
    format!(
        "// @generated by qed cartridge `rust-axum` from model {} version {}, profile `{}`.\n\
         // Do not edit: change the model, then run `qed gen`.\n",
        view.model.name, view.model.version, view.platform.profile
    )
}

pub fn header_for(view: &View<'_>) -> String {
    header(view)
}

fn doc_of(text: &Option<String>, indent: usize) -> String {
    text.as_deref()
        .map(|t| doc::rust(t, &pad(indent)))
        .unwrap_or_default()
}

fn gen_enum(e: &EnumView) -> String {
    let mut s = String::from("\n");
    s.push_str(&doc_of(&e.description, 0));
    s.push_str("#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]\n");
    s.push_str(&format!("pub enum {} {{\n", e.name));
    for (variant, text, description) in &e.variants {
        s.push_str(&doc_of(description, 4));
        if variant != text {
            s.push_str(&format!("    #[serde(rename = {})]\n", rust::string(text)));
        }
        s.push_str(&format!("    {variant},\n"));
    }
    s.push_str("}\n");
    if !e.stored {
        return s;
    }
    s.push_str(&format!(
        "\nimpl {} {{\n    /// The stored text.\n    pub fn as_str(self) -> &'static str {{\n        match self {{\n",
        e.name
    ));
    for (variant, text, _) in &e.variants {
        s.push_str(&format!(
            "            {}::{variant} => {},\n",
            e.name,
            rust::string(text)
        ));
    }
    s.push_str("        }\n    }\n}\n");
    s.push_str(&format!(
        "\nimpl FromStr for {} {{\n    type Err = UnknownLiteral;\n\n    fn from_str(s: &str) -> Result<Self, Self::Err> {{\n        match s {{\n",
        e.name
    ));
    for (variant, text, _) in &e.variants {
        s.push_str(&format!(
            "            {} => Ok({}::{variant}),\n",
            rust::string(text),
            e.name
        ));
    }
    s.push_str("            _ => Err(UnknownLiteral(s.to_string())),\n        }\n    }\n}\n");
    s
}

fn gen_struct(c: &ClassView<'_>) -> String {
    let has_initial = |f: &Field<'_>| f.attr.is_some_and(|a| a.initial.is_some());
    let mut s = String::from("\n");
    s.push_str(&doc_of(&c.class.description, 0));
    s.push_str("#[derive(Debug, Clone, PartialEq, Serialize)]\n");
    s.push_str(&format!("pub struct {} {{\n", c.name));
    for f in &c.fields {
        s.push_str(&doc_of(&f.column.comment, 4));
        s.push_str(&format!("    pub {}: {},\n", f.ident, f.ty));
    }
    s.push_str("}\n");

    let empty = c.editable().next().is_none();
    s.push_str(&format!(
        "\n/// A new {}, as a client creates it.\n#[derive(Debug, Deserialize)]\n#[serde(deny_unknown_fields)]\npub struct {} {{{}",
        c.class.name,
        c.new_name(),
        if empty { "" } else { "\n" }
    ));
    for f in c.editable() {
        if has_initial(f) {
            // Absent: the initial value of the model.
            if f.column.nullable {
                s.push_str("    #[serde(default, deserialize_with = \"present\")]\n");
            } else {
                s.push_str("    #[serde(default)]\n");
            }
            s.push_str(&format!(
                "    pub {}: {},\n",
                f.ident,
                rust::optional(&f.ty)
            ));
            continue;
        }
        // A list is empty unless given.
        if f.column.nullable || f.column.max_elements.is_some() {
            s.push_str("    #[serde(default)]\n");
        }
        s.push_str(&format!("    pub {}: {},\n", f.ident, f.ty));
    }
    s.push_str("}\n");

    s.push_str(&format!(
        "\n/// Changes to {}: absent fields stay as they are{}.\n#[derive(Debug, Deserialize)]\n#[serde(deny_unknown_fields)]\npub struct {} {{{}",
        c.class.name,
        if c.machine.is_some() {
            "; the state changes only through events"
        } else {
            ""
        },
        c.changes_name(),
        if empty { "" } else { "\n" }
    ));
    for f in c.editable() {
        if f.column.nullable {
            s.push_str("    #[serde(default, deserialize_with = \"present\")]\n");
            s.push_str(&format!(
                "    pub {}: {},\n",
                f.ident,
                rust::optional(&f.ty)
            ));
        } else {
            s.push_str("    #[serde(default)]\n");
            s.push_str(&format!(
                "    pub {}: {},\n",
                f.ident,
                rust::optional(&f.ty)
            ));
        }
    }
    s.push_str("}\n");
    s
}

fn gen_params(view: &View<'_>, c: &ClassView<'_>) -> Result<String, CartridgeError> {
    let mut s = String::new();
    for e in &c.events {
        if e.params.is_empty() {
            continue;
        }
        s.push_str(&format!(
            "\n/// The parameters of `{}`.\n#[derive(Debug, Deserialize)]\n#[serde(deny_unknown_fields)]\npub struct {} {{\n",
            e.name,
            c.params_name(e)
        ));
        for p in e.params {
            let (ty, _) = prim_type(view.model, &p.r#type).ok_or_else(|| {
                unsupported(
                    &e.transitions[0].id,
                    format!("parameter {} has a class type", p.name),
                )
            })?;
            s.push_str(&format!(
                "    pub {}: {ty},\n",
                rust::ident(&rust::snake(&p.name))
            ));
        }
        s.push_str("}\n");
    }
    Ok(s)
}

const SUPPORT: &str = r#"
/// A rule of the model that does not hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Violation {
    /// The rule's id in the model.
    pub element: &'static str,
    pub message: &'static str,
}

/// An event that cannot happen now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    /// The state machine or transition involved, by its id in the model.
    pub element: &'static str,
    pub message: String,
}
"#;

const RULE: &str = r#"
impl Violation {
    fn rule(element: &'static str, message: &'static str) -> Self {
        Violation { element, message }
    }
}
"#;

const CONDITION: &str = r#"
/// Refuse an event whose condition does not hold.
fn refuse(element: &'static str, message: &str) -> Result<(), Refusal> {
    Err(Refusal {
        element,
        message: message.to_string(),
    })
}
"#;

const NOT_ALLOWED: &str = r#"
/// Refuse an event that cannot happen in the current state.
fn not_allowed(element: &'static str, event: &str, state: &str) -> Result<(), Refusal> {
    Err(Refusal {
        element,
        message: format!("{event} cannot happen in the state {state}"),
    })
}
"#;

const UNKNOWN: &str = r#"
/// Stored text that is not one of an enumeration's values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLiteral(pub String);

impl fmt::Display for UnknownLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown value {:?}", self.0)
    }
}

impl std::error::Error for UnknownLiteral {}
"#;

const PRESENT: &str = r#"
/// A field that is present in a request, possibly as `null`: `Some(None)`
/// clears an optional value, an absent field keeps it.
fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
"#;

/// `src/model.rs`.
pub fn model_rs(view: &View<'_>) -> Result<String, CartridgeError> {
    let mut s = header(view);
    s.push_str(&format!(
        "//! The domain of `{}`: one type per class, with its rules and its life\n\
         //! cycle. Pure code, without storage or HTTP, generated from the model.\n",
        view.model.name
    ));
    let stored_enums = view.enums.iter().any(|e| e.stored);
    let nullable = view
        .classes
        .iter()
        .any(|c| c.editable().any(|f| f.column.nullable));
    let mut uses = Vec::new();
    if stored_enums {
        uses.push("use std::fmt;\nuse std::str::FromStr;\n".to_string());
    }
    let mut external = Vec::new();
    if let Some(times) = times_use(view) {
        external.push(times);
    }
    if view.any_type(&rust::value_type(ValueKind::Decimals)) {
        external.push("use rust_decimal::Decimal;".to_string());
    }
    if nullable {
        external.push("use serde::{Deserialize, Deserializer, Serialize};".to_string());
    } else {
        external.push("use serde::{Deserialize, Serialize};".to_string());
    }
    external.push("use uuid::Uuid;".to_string());
    s.push('\n');
    for u in &uses {
        s.push_str(u);
        s.push('\n');
    }
    s.push_str(&external.join("\n"));
    s.push('\n');
    s.push_str(SUPPORT);
    let any_condition = view.classes.iter().any(|c| {
        c.events.iter().any(|e| {
            let mut handled = BTreeSet::new();
            let mut guarded = BTreeSet::new();
            for t in &e.transitions {
                if t.guard.is_some() {
                    guarded.insert(&t.source);
                } else {
                    handled.insert(&t.source);
                }
            }
            guarded.iter().any(|g| !handled.contains(g))
        })
    });
    let any_not_allowed = view.classes.iter().any(|c| {
        c.machine.as_ref().is_some_and(|(m, _)| {
            c.events.iter().any(|e| {
                let sources: BTreeSet<&String> = e.transitions.iter().map(|t| &t.source).collect();
                m.states.len() > sources.len()
            })
        })
    });
    // As `violations` checks them: ranges, sizes, lengths and formats.
    let any_range = view.classes.iter().any(|c| {
        c.fields.iter().any(|f| {
            f.attr.is_some_and(|a| {
                a.range.is_some()
                    || a.minimum_length.is_some()
                    || a.format.is_some()
                    || f.column.max_elements.is_some()
                    || f.column.max_length.is_some()
            })
        })
    });
    let any_param_range = view.classes.iter().any(|c| {
        c.events
            .iter()
            .any(|e| e.params.iter().any(|p| p.range.is_some()))
    }) || view
        .model
        .queries
        .iter()
        .any(|q| q.params.iter().any(crate::formats::checked));
    if any_range || view.classes.iter().any(|c| !c.rules.is_empty()) {
        s.push_str(RULE);
    }
    if any_condition || any_param_range {
        s.push_str(CONDITION);
    }
    if any_not_allowed {
        s.push_str(NOT_ALLOWED);
    }
    if stored_enums {
        s.push_str(UNKNOWN);
    }
    if nullable {
        s.push_str(PRESENT);
    }
    for e in &view.enums {
        s.push_str(&gen_enum(e));
    }
    s.push_str(&crate::nested::types(view)?);
    s.push_str(&functions::gen_functions(view)?);
    s.push_str(&crate::formats::functions(view.model));
    for c in &view.classes {
        s.push_str(&gen_struct(c));
        s.push_str(&gen_params(view, c)?);
        s.push_str(&gen_impl(view, c)?);
        s.push_str(&crate::query::model_part(view, c)?);
    }
    Ok(s)
}
