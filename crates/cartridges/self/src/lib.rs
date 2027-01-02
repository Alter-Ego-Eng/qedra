//! The `self` cartridge: generates qed's own IR (Rust types and Lean
//! structures) from the metamodel `model/self/qed.tuml`. Its output is
//! committed in `generated/self/` and must be a fixed point: regenerating
//! with the current qed reproduces it byte for byte (stage S1 of self-hosting).
//!
//! Mapping:
//! - an enumeration becomes a Rust `enum` and a Lean `inductive`;
//! - a concrete class becomes a Rust `struct` and a Lean `structure`;
//! - an abstract class becomes a tagged union (Rust `enum` with struct
//!   variants, Lean `inductive`), one variant per subclass; JSON is externally
//!   tagged on both sides;
//! - `optional` maps to `Option`, `list of` and `one or more` to `Vec`/`Array`,
//!   `reference to` to `Id` (a qualified name).

use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::ir::{AttrKind, Attribute, Class, Expr, Model, PrimType, TypeRef};

pub struct SelfCartridge;

/// The module a metamodel generates: `IR` for the model `Qed` (qed's IR),
/// the model's own name otherwise (for example `Psm`). Output goes to
/// `rust/<module in lowercase>.rs` and `lean/QedSelf/<module>.lean`, in the
/// Lean namespace `Qed.<module>`.
pub fn module(model: &Model) -> String {
    if model.name == "Qed" {
        "IR".to_string()
    } else {
        model.name.clone()
    }
}

impl Cartridge for SelfCartridge {
    fn id(&self) -> &'static str {
        "self"
    }
    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["self"]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        // qed's processes: each state machine as its states and the
        // attribute holding the current one (`machines.rs`).
        let lowered = machines::lower(input.model)?;
        let mut meta = Meta::new(&lowered)?;
        meta.used = input.used;
        let module = module(input.model);
        out.emit(
            format!("rust/{}.rs", module.to_ascii_lowercase()),
            meta.rust()?
                + &meta.rust_ops()?
                + &meta.rust_rules()?
                + &meta.rust_queries()?
                + &meta.rust_machines()?
                + &meta.rust_scenarios()?
                + &meta.rust_examples()?,
        )?;
        out.emit(format!("lean/QedSelf/{module}.lean"), meta.lean()?)?;
        // The sentences' printing grammar, compiled (step 56a).
        if input.model.name == "Sentences" {
            out.emit("rust/printer.rs".to_string(), printer::tuml()?)?;
            out.emit("rust/sentences_of.rs".to_string(), transformation::tuml()?)?;
            // ... and read back by the same grammar (step 56b).
            out.emit("rust/model_parser.rs".to_string(), reader::models()?)?;
        }
        // The printing grammar of patches, compiled.
        if input.model.name == "Patches" {
            out.emit(
                "rust/patch_printer.rs".to_string(),
                printer::patches(input.model)?,
            )?;
            // ... and read back by the same grammar (step 56b).
            out.emit(
                "rust/patch_parser.rs".to_string(),
                parser::patches(input.model)?,
            )?;
            // The answer that says no instead of a patch (step 63b).
            out.emit(
                "rust/refusal_printer.rs".to_string(),
                printer::refusals(input.model)?,
            )?;
            out.emit(
                "rust/refusal_parser.rs".to_string(),
                parser::refusals(input.model)?,
            )?;
        }
        // Questions and answers: printed and read by their grammars (step 55).
        if input.model.name == "Questions" {
            out.emit(
                "rust/question_printer.rs".to_string(),
                printer::questions(input.model)?,
            )?;
            out.emit(
                "rust/question_parser.rs".to_string(),
                parser::questions(input.model)?,
            )?;
        }
        if input.model.name == "Answers" {
            out.emit(
                "rust/answer_printer.rs".to_string(),
                printer::answers(input.model)?,
            )?;
            out.emit(
                "rust/answer_parser.rs".to_string(),
                parser::answers(input.model)?,
            )?;
        }
        // The interface of qed as a library, and its bindings (step 60).
        if input.model.name == "Library" {
            library::emit(input.model, out)?;
        }
        // The transformation language's printing grammar, compiled.
        if input.model.name == "Transformation" {
            out.emit(
                "rust/transformation_printer.rs".to_string(),
                printer::transformation(input.model)?,
            )?;
            // ... and read back by the same grammar (step 56b), the values
            // and conditions left to the transformation parser.
            out.emit(
                "rust/transformation_parser.rs".to_string(),
                parser::transformations(input.model)?,
            )?;
        }
        Ok(())
    }
}

fn unsupported(element: &str, reason: &str) -> CartridgeError {
    CartridgeError::Unsupported {
        element: element.to_string(),
        reason: reason.to_string(),
    }
}

/// The metamodel, indexed for generation.
struct Meta<'m> {
    model: &'m Model,
    /// The models this one uses (step 32a): packages of one metamodel.
    used: &'m [Model],
    /// The Lean operation being generated (`ops.rs`).
    lean_op: ops::LeanOpCell,
    /// The data structures, made by `model/transformations/structure.tuml`.
    st: Structure,
}

impl<'m> Meta<'m> {
    fn new(model: &'m Model) -> Result<Self, CartridgeError> {
        // Unions one level deep, of concrete kinds, are checked by
        // `model/transformations/self.tuml` before.
        Ok(Self {
            model,
            used: &[],
            lean_op: Default::default(),
            st: qed_cartridge_api::structure::structure(model)?,
        })
    }

    /// The fields of each member of a class: the class itself, or each of
    /// its kinds if it is abstract, as the structure gives them.
    fn members(&self, c: &Class) -> Vec<(&str, &Option<String>, &[Field])> {
        let Some(r) = self.st.records.iter().find(|r| r.name == c.name) else {
            return Vec::new();
        };
        if r.union {
            r.variants
                .iter()
                .map(|v| (v.name.as_str(), &v.description, v.fields.as_slice()))
                .collect()
        } else {
            vec![(r.name.as_str(), &r.description, r.fields.as_slice())]
        }
    }

    fn is_variant(&self, c: &Class) -> bool {
        c.superclass.is_some()
    }

    /// Whether an abstract class of the metamodel gives the attribute to
    /// its kinds (read through an accessor).
    fn given_to_kinds(&self, a: &Attribute) -> bool {
        self.model
            .classes
            .iter()
            .any(|k| k.r#abstract && k.attrs.iter().any(|x| x.id == a.id))
    }

    /// The fields an abstract class gives its kinds, as the structure types
    /// them (the first fields of each kind), with the kinds' names.
    fn given(&self, c: &Class) -> (Vec<&Field>, Vec<&str>) {
        if !c.r#abstract || c.attrs.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let members = self.members(c);
        let Some((_, _, fields)) = members.first() else {
            return (Vec::new(), Vec::new());
        };
        (
            fields.iter().take(c.attrs.len()).collect(),
            members.iter().map(|(n, _, _)| *n).collect(),
        )
    }

    /// The union a kind is a variant of, and the kind's fields as the
    /// structure gives them (positional in Lean).
    fn variant_of(&self, c: &Class) -> Option<(&'m Class, Vec<&Field>, usize)> {
        let sup = c.superclass.as_ref()?;
        let u = self.model.classes.iter().find(|k| &k.name == sup)?;
        let members = self.members(u);
        let kinds = members.len();
        let (_, _, fields) = members.into_iter().find(|(n, _, _)| *n == c.name)?;
        Some((u, fields.iter().collect(), kinds))
    }

    /// Fields of a top-level class, or of a variant (inherited ones first).
    fn fields(&self, c: &'m Class) -> Vec<&'m Attribute> {
        let mut out = Vec::new();
        if let Some(sup) = &c.superclass
            && let Some(parent) = std::iter::once(self.model)
                .chain(self.used.iter())
                .flat_map(|m| &m.classes)
                .find(|p| &p.name == sup)
        {
            out.extend(parent.attrs.iter());
        }
        out.extend(c.attrs.iter());
        out
    }

    // ---- Rust -----------------------------------------------------------

    fn rust(&self) -> Result<String, CartridgeError> {
        let st = &self.st;
        let rust_target = qed_cartridge_api::targets::rust();
        let field_type = |f: &qed_cartridge_api::structure::Field| {
            qed_cartridge_api::structure::field_type(rust_target, f)
        };
        let mut s = format!(
            "// @generated by qed cartridge `self` from model/self/{}.tuml. Do not edit.\n",
            self.model.name.to_ascii_lowercase()
        );
        s.push_str(
            "// Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\n",
        );
        // Packages whose types this one holds by value: used, and passed on
        // so that `crate::ir::Expr` names the type wherever it is declared.
        // Sorted, as rustfmt orders them.
        // A package another imported package passes on already is left out:
        // its names come through that one, and a second glob is unused.
        let imports = self.value_imports();
        let mut uses: Vec<String> = imports
            .iter()
            .filter(|m| {
                !imports
                    .iter()
                    .any(|k| k.name != m.name && passes_on(k, m, self.used))
            })
            .map(|m| format!("pub use super::{}::*;\n", module(m).to_ascii_lowercase()))
            .collect();
        uses.sort();
        s.push_str(&uses.concat());
        if !self.value_imports().is_empty() {
            s.push('\n');
        }
        // A package of operations only (the naming conventions) derives
        // nothing.
        if !self.model.enums.is_empty() || !self.model.classes.is_empty() {
            s.push_str("use schemars::JsonSchema;\nuse serde::{Deserialize, Serialize};\n\n");
        }
        s.push_str(
            "/// Qualified-name element identifier, e.g. `Order.Lifecycle.Paid`.\n\
             pub type Id = String;\n\n\
             /// Exact decimal literal, kept as text.\n\
             pub type Decimal = String;\n",
        );
        // The types this package declares (the definitions of its JSON
        // Schema file, step 32c): enumerations, then classes, as written.
        s.push_str(
            "\n/// The enumerations and classes this package declares, in the order of the model.\n\
             #[rustfmt::skip]\npub const DECLARED: &[&str] = &[\n",
        );
        for name in st
            .choices
            .iter()
            .map(|e| &e.name)
            .chain(st.records.iter().map(|r| &r.name))
        {
            s.push_str(&format!("    {name:?},\n"));
        }
        s.push_str("];\n");
        const DERIVE: &str =
            "#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]\n";
        for e in &st.choices {
            s.push('\n');
            s.push_str(&rust_doc(&e.description, ""));
            s.push_str(&format!("{DERIVE}pub enum {} {{\n", e.name));
            for l in &e.values {
                s.push_str(&rust_doc(&l.description, "    "));
                s.push_str(&format!("    {},\n", l.name));
            }
            s.push_str("}\n");
            s.push_str(&rust_catalogue(e));
        }
        for c in &st.records {
            s.push('\n');
            s.push_str(&rust_doc(&c.description, ""));
            if c.union {
                s.push_str(&format!(
                    "{DERIVE}#[serde(rename_all_fields = \"camelCase\", deny_unknown_fields)]\npub enum {} {{\n",
                    c.name
                ));
                let rendered: Vec<(String, Vec<String>, String)> = c
                    .variants
                    .iter()
                    .map(|v| {
                        let fields = v
                            .fields
                            .iter()
                            .map(|f| format!("{}: {}", rust_ident(&snake(&f.name)), field_type(f)))
                            .collect();
                        (v.name.clone(), fields, rust_doc(&v.description, "    "))
                    })
                    .collect();
                // rustfmt writes a struct variant on one line when its
                // fields fit within `struct_variant_width` (35), each variant
                // on its own; but when some variants span several lines (a
                // doc comment counts) and others one, every struct variant
                // spans several.
                let one_line = |name: &str, fields: &[String]| {
                    if fields.is_empty() {
                        name.to_string()
                    } else {
                        format!("{name} {{ {} }}", fields.join(", "))
                    }
                };
                let fits = |fields: &[String]| fields.join(", ").len() <= 35;
                let documented = rendered.iter().filter(|(_, _, d)| !d.is_empty()).count();
                let mixed = if documented == rendered.len() {
                    false
                } else {
                    documented > 0 || rendered.iter().any(|(_, f, _)| !fits(f))
                };
                for (name, fields, doc) in &rendered {
                    s.push_str(doc);
                    if fields.is_empty() || (!mixed && fits(fields)) {
                        s.push_str(&format!("    {},\n", one_line(name, fields)));
                    } else {
                        s.push_str(&format!("    {name} {{\n"));
                        for f in fields {
                            s.push_str(&format!("        {f},\n"));
                        }
                        s.push_str("    },\n");
                    }
                }
                s.push_str("}\n");
            } else {
                s.push_str(&format!(
                    "{DERIVE}#[serde(rename_all = \"camelCase\", deny_unknown_fields)]\npub struct {} {{\n",
                    c.name
                ));
                for f in &c.fields {
                    s.push_str(&rust_doc(&f.description, "    "));
                    s.push_str(&format!(
                        "    pub {}: {},\n",
                        rust_ident(&snake(&f.name)),
                        field_type(f)
                    ));
                }
                s.push_str("}\n");
            }
        }
        for c in &self.model.classes {
            if c.r#abstract && !self.is_variant(c) {
                s.push_str(&self.rust_children(c));
            }
        }
        Ok(s)
    }

    /// The walk over a recursive abstract class (step 32d): the direct
    /// parts of each value that are of the class itself, in the order of
    /// the model, so that a new kind is walked by every generic pass
    /// (`qed_model::expr`) without editing a hand-written match.
    fn rust_children(&self, c: &Class) -> String {
        let mut arms = vec![];
        let mut leaves = false;
        // The fields of each kind that hold the union itself, as the
        // structure transformation makes them.
        for (variant, _, fields) in self.members(c) {
            let own: Vec<&Field> = fields.iter().filter(|f| holds_named(f, &c.name)).collect();
            if own.is_empty() {
                leaves = true;
                continue;
            }
            let names: Vec<String> = own.iter().map(|f| rust_ident(&snake(&f.name))).collect();
            let parts: Vec<String> = own
                .iter()
                .zip(&names)
                .map(|(f, n)| match f.shape {
                    Shape::Many => format!("{n}.iter_mut()"),
                    Shape::Optional => format!("{n}.as_deref_mut()"),
                    Shape::Single => format!("Some(&mut **{n})"),
                })
                .collect();
            arms.push((variant.to_string(), names, parts));
        }
        if arms.is_empty() {
            return String::new();
        }
        let name = &c.name;
        let mut out = format!("\nimpl {name} {{\n");
        for (mutable, method) in [(false, "children"), (true, "children_mut")] {
            let r = if mutable { "&mut " } else { "&" };
            out.push_str(&format!(
                "    /// The direct parts of this value that are {} too, in the order of the model.\n    #[rustfmt::skip]\n    pub fn {method}({r}self) -> Vec<{r}{name}> {{\n        match self {{\n",
                article_name(name)
            ));
            for (variant, names, parts) in &arms {
                let parts: Vec<String> = parts
                    .iter()
                    .map(|p| {
                        if mutable {
                            p.clone()
                        } else {
                            p.replace("_mut()", "()").replace("&mut **", "&**")
                        }
                    })
                    .collect();
                let single = parts.iter().all(|p| p.starts_with("Some("));
                let body = if single {
                    format!(
                        "vec![{}]",
                        parts
                            .iter()
                            .map(|p| p[5..p.len() - 1].to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                } else {
                    // `chain` takes any `IntoIterator`: only the first
                    // part needs to be an iterator.
                    let chained: Vec<String> = parts
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            match (p.strip_prefix("Some(").and_then(|q| q.strip_suffix(')')), i) {
                                (Some(single), _) => format!("std::iter::once({single})"),
                                (None, 0) if p.ends_with("iter()") || p.ends_with("iter_mut()") => {
                                    p.clone()
                                }
                                (None, 0) => format!("{p}.into_iter()"),
                                (None, _) => p.clone(),
                            }
                        })
                        .collect();
                    format!(
                        "{}{}.collect()",
                        chained[0],
                        chained[1..]
                            .iter()
                            .map(|c| format!(".chain({c})"))
                            .collect::<String>()
                    )
                };
                out.push_str(&format!(
                    "            {name}::{variant} {{ {}, .. }} => {body},\n",
                    names.join(", ")
                ));
            }
            if leaves {
                out.push_str("            _ => Vec::new(),\n");
            }
            out.push_str("        }\n    }\n");
            if !mutable {
                out.push('\n');
            }
        }
        out.push_str("}\n");
        out
    }

    // ---- Lean -----------------------------------------------------------

    /// Top-level classes in dependency order: a class comes after every class
    /// it contains. Declaration order breaks ties, so the order is deterministic.
    fn lean_order(&self) -> Result<Vec<&'m Class>, CartridgeError> {
        let tops: Vec<&Class> = self
            .model
            .classes
            .iter()
            .filter(|c| !self.is_variant(c))
            .collect();
        let index: BTreeMap<&str, &Class> = tops.iter().map(|c| (c.name.as_str(), *c)).collect();
        // A record depends on the records its fields hold (references
        // hold identifiers), as the structure transformation makes them.
        let deps = |c: &Class| -> Vec<&'m str> {
            let mut out = Vec::new();
            for (_, _, fields) in self.members(c) {
                for f in fields {
                    if let Some(t) = f.named.as_deref().and_then(|n| index.get(n))
                        && t.name != c.name
                    {
                        out.push(t.name.as_str());
                    }
                }
            }
            out
        };
        let mut done: BTreeSet<&str> = BTreeSet::new();
        let mut visiting: BTreeSet<&str> = BTreeSet::new();
        let mut order = Vec::new();
        fn visit<'a>(
            c: &'a Class,
            index: &BTreeMap<&str, &'a Class>,
            deps: &dyn Fn(&Class) -> Vec<&'a str>,
            done: &mut BTreeSet<&'a str>,
            visiting: &mut BTreeSet<&'a str>,
            order: &mut Vec<&'a Class>,
        ) -> Result<(), CartridgeError> {
            if done.contains(c.name.as_str()) {
                return Ok(());
            }
            if !visiting.insert(c.name.as_str()) {
                return Err(unsupported(&c.id, "mutually recursive classes"));
            }
            for d in deps(c) {
                visit(index[d], index, deps, done, visiting, order)?;
            }
            visiting.remove(c.name.as_str());
            done.insert(c.name.as_str());
            order.push(c);
            Ok(())
        }
        for c in &tops {
            visit(c, &index, &deps, &mut done, &mut visiting, &mut order)?;
        }
        Ok(order)
    }

    fn lean(&self) -> Result<String, CartridgeError> {
        const DERIVING: &str = "  deriving Repr, BEq, DecidableEq, Inhabited\n";
        // Lean derives no `DecidableEq` for a nested inductive (one that
        // holds a list or an optional value of itself), nor for what
        // contains one.
        const NESTED: &str = "  deriving Repr, BEq, Inhabited\n";
        let nested = self.nested();
        let deriving = |c: &Class| {
            if nested.contains(c.name.as_str()) {
                NESTED
            } else {
                DERIVING
            }
        };
        let module = module(self.model);
        let mut s = format!(
            "-- @generated by qed cartridge `self` from model/self/{}.tuml. Do not edit.\n\
             -- Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\n\
             import QedJson\n{}{}\nnamespace Qed.{module}\n\nopen QedJson (Json ToJson FromJson toJson fromJson?)\n{}\n",
            self.model.name.to_ascii_lowercase(),
            // Packages held by value (step 32b): imported, and their types
            // exported into this namespace, so that `open Qed.IR` sees them.
            self.value_imports()
                .iter()
                .map(|m| format!("import QedSelf.{}\n", crate::module(m)))
                .collect::<String>(),
            // Closures (`… is reachable from …`) are decided by `QedRules`.
            // Texts too: shapes, parts and texts made from texts (step 35e).
            if self
                .model
                .classes
                .iter()
                .flat_map(|c| &c.invariants)
                .map(|r| &r.expr)
                .chain(
                    self.model
                        .operations
                        .iter()
                        .flat_map(|o| &o.cases)
                        .flat_map(|c| c.condition.iter().chain(&c.result)),
                )
                .any(|r| {
                    qed_model::expr::any(r, &|e| {
                        matches!(
                            e,
                            Expr::Reachable { .. }
                                | Expr::TextTest { .. }
                                | Expr::Contains { .. }
                                | Expr::Slice { .. }
                                | Expr::Lowercase { .. }
                                | Expr::Spell { .. }
                                | Expr::EachWord { .. }
                        )
                    })
                })
            {
                "import QedRules\n"
            } else {
                ""
            },
            self.value_imports()
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    // `Id` and `Decimal` from the first package only: each
                    // package defines its own, and two would be ambiguous.
                    let shared: &[&str] = if i == 0 { &["Id", "Decimal"] } else { &[] };
                    // The rules too: `Multiplicity.aMultiplicityIsARange`
                    // is not reached through the exported `Multiplicity`.
                    let rules = m.classes.iter().flat_map(|c| {
                        c.invariants
                            .iter()
                            .map(move |r| format!("{}.{}", c.name, lean_ident(&last(&r.id))))
                    });
                    let names: Vec<String> = shared
                        .iter()
                        .map(|s| (*s).to_string())
                        .chain(m.enums.iter().map(|e| e.name.clone()))
                        .chain(
                            m.classes
                                .iter()
                                .filter(|c| c.superclass.is_none())
                                .map(|c| c.name.clone()),
                        )
                        .chain(rules)
                        .collect();
                    format!("export Qed.{} ({})\n", crate::module(m), names.join(" "))
                })
                .collect::<String>()
        );
        // With imported packages, `Id` and `Decimal` are theirs, exported
        // above: one constant each, never two that `open` makes ambiguous.
        if self.value_imports().is_empty() {
            s.push_str(
                "\
                 /-- Qualified-name element identifier, e.g. `Order.Lifecycle.Paid`. -/\n\
                 abbrev Id := String\n\n\
                 /-- Exact decimal literal, kept as text. -/\n\
                 abbrev Decimal := String\n",
            );
        }
        for e in &self.st.choices {
            s.push('\n');
            s.push_str(&lean_doc(&e.description, ""));
            s.push_str(&format!("inductive {} where\n", e.name));
            for l in &e.values {
                s.push_str(&lean_doc(&l.description, "  "));
                s.push_str(&format!("  | {}\n", lean_ident(&l.name)));
            }
            s.push_str(DERIVING);
            // Canonical JSON: the value's name.
            s.push_str(&format!("\ninstance : ToJson {} where\n  toJson\n", e.name));
            for l in &e.values {
                s.push_str(&format!(
                    "    | .{} => .str \"{}\"\n",
                    lean_ident(&l.name),
                    l.name
                ));
            }
            s.push_str(&format!(
                "\ninstance : FromJson {} where\n  fromJson?\n",
                e.name
            ));
            for l in &e.values {
                s.push_str(&format!(
                    "    | .str \"{}\" => .ok .{}\n",
                    l.name,
                    lean_ident(&l.name)
                ));
            }
            s.push_str(&format!("    | _ => .error \"expected a {}\"\n", e.name));
            s.push_str(&lean_catalogue(e));
        }
        for c in self.lean_order()? {
            s.push('\n');
            // A list of the union itself is a list type of its own, defined
            // with it, so that Lean derives decidable equality (it derives
            // none for `Array` of the type being defined).
            let listed = c.r#abstract && self.listed(c);
            if listed {
                s.push_str("mutual\n");
            }
            s.push_str(&lean_doc(&c.description, ""));
            if c.r#abstract {
                s.push_str(&format!("inductive {} where\n", c.name));
                for (name, description, fields) in self.members(c) {
                    s.push_str(&lean_doc(description, "  "));
                    s.push_str(&format!("  | {}", lean_ident(name)));
                    for f in fields {
                        let t = if listed && is_self_list(f, &c.name) {
                            format!("{}List", c.name)
                        } else {
                            lean_type(f)
                        };
                        s.push_str(&format!(" ({} : {t})", lean_ident(&f.name)));
                    }
                    s.push('\n');
                }
                if listed {
                    let n = &c.name;
                    s.push_str(&format!(
                        "/-- A list of {an}, defined with it. -/\n\
                         inductive {n}List where\n  | nil\n  | cons (head : {n}) (tail : {n}List)\n\
                         end\n\
                         deriving instance Repr, BEq, DecidableEq for {n}, {n}List\n\
                         instance : Inhabited {n}List := ⟨.nil⟩\n\
                         deriving instance Inhabited for {n}\n\
                         \n\
                         def {n}List.toArray : {n}List → Array {n}\n  | .nil => #[]\n  | .cons h t => #[h] ++ t.toArray\n\
                         \n\
                         def {n}List.ofList : List {n} → {n}List\n  | [] => .nil\n  | h :: t => .cons h ({n}List.ofList t)\n\
                         \n\
                         def {n}List.ofArray (xs : Array {n}) : {n}List := {n}List.ofList xs.toList\n",
                        an = article_name(n)
                    ));
                } else {
                    s.push_str(deriving(c));
                }
                s.push_str(&self.lean_variant_codec(c));
            } else {
                let members = self.members(c);
                let fields = members.first().map_or(&[][..], |(_, _, f)| f);
                s.push_str(&format!("structure {} where\n", c.name));
                for f in fields {
                    s.push_str(&lean_doc(&f.description, "  "));
                    s.push_str(&format!("  {} : {}\n", lean_ident(&f.name), lean_type(f)));
                }
                s.push_str(deriving(c));
                s.push_str(&self.lean_structure_codec(c));
            }
        }
        s.push_str(&self.lean_ops()?);
        s.push_str(&self.lean_rules()?);
        s.push_str(&self.lean_queries()?);
        s.push_str(&self.lean_machines()?);
        s.push_str(&format!("\nend Qed.{module}\n"));
        Ok(s)
    }
}

/// A comparison operator in Lean.
fn comparison(op: &qed_model::ir::BinaryOp) -> &'static str {
    use qed_model::ir::BinaryOp as B;
    match op {
        B::Eq => "=",
        B::Ne => "≠",
        B::Lt | B::Earlier => "<",
        B::Le => "≤",
        B::Gt | B::Later => ">",
        B::Ge => "≥",
        B::Add => "+",
        B::Sub => "-",
        B::Mul => "*",
        B::Div => "/",
        B::Pow => "^",
        B::And => "∧",
        B::Or => "∨",
    }
}

/// The last segment of a qualified id: `StateMachine.transitionEndsAreStates`.
fn last(id: &str) -> String {
    id.rsplit('.').next().unwrap_or(id).to_string()
}

impl Meta<'_> {
    /// The used models whose types this model's classes hold by value, in
    /// the order of `uses`: what its generated module imports. Types named
    /// by reference are identifiers and need no import, so packages may
    /// refer to each other while their imports form no cycle.
    fn value_imports(&self) -> Vec<&Model> {
        let own: BTreeSet<&str> = self
            .model
            .enums
            .iter()
            .map(|e| e.name.as_str())
            .chain(self.model.classes.iter().map(|c| c.name.as_str()))
            .collect();
        let held: BTreeSet<&str> = self
            .model
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .filter(|a| a.kind == AttrKind::Value)
            .map(|a| &a.r#type)
            // The parameters of rules too (`with source (Model)`, step 28c).
            .chain(
                self.model
                    .classes
                    .iter()
                    .flat_map(|c| &c.invariants)
                    .flat_map(|r| &r.params)
                    .map(|p| &p.r#type),
            )
            .filter_map(|t| match t {
                TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => {
                    Some(target.as_str())
                }
                TypeRef::PrimTypeRef { .. } => None,
            })
            .filter(|t| !own.contains(t))
            .collect();
        self.model
            .uses
            .iter()
            .filter_map(|u| self.used.iter().find(|m| m.name == *u))
            .filter(|m| {
                m.enums.iter().any(|e| held.contains(e.name.as_str()))
                    || m.classes.iter().any(|c| held.contains(c.name.as_str()))
            })
            .collect()
    }
}

mod examples;
mod lean_rules;
mod lean_types;
mod library;
mod machines;
mod ops;
pub mod parser;
pub mod printer;
mod queries;
pub mod reader;
mod rust_rules;
mod spelling;
pub mod transformation;
use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_cartridge_api::structure::{Field, Shape, Structure};
use spelling::*;

/// Whether package `k` passes on the names of package `m`: it holds a type of
/// `m` by value, or passes on a package that does.
fn passes_on(k: &Model, m: &Model, all: &[Model]) -> bool {
    fn held(k: &Model) -> BTreeSet<&str> {
        k.classes
            .iter()
            .flat_map(|c| &c.attrs)
            .filter(|a| a.kind == AttrKind::Value)
            .filter_map(|a| match &a.r#type {
                TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => {
                    Some(target.as_str())
                }
                TypeRef::PrimTypeRef { .. } => None,
            })
            .collect()
    }
    fn declares(m: &Model, t: &str) -> bool {
        m.enums.iter().any(|e| e.name == t) || m.classes.iter().any(|c| c.name == t)
    }
    let h = held(k);
    k.uses
        .iter()
        .filter_map(|u| all.iter().find(|x| x.name == *u))
        .filter(|u| h.iter().any(|t| declares(u, t)))
        .any(|u| u.name == m.name || passes_on(u, m, all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(snake("irVersion"), "ir_version");
        assert_eq!(rust_ident("type"), "r#type");
        assert_eq!(rust_ident("abstract"), "r#abstract");
        assert_eq!(rust_ident("name"), "name");
    }

    /// An event's parameters are arguments, checked against their range;
    /// one event whose transitions take different parameters is refused.
    #[test]
    fn processes_it_cannot_generate_are_refused() {
        let text = "Model M, version 1.\n\nA Run has:\n  - count: integer from 0 to 9, initially 0\n\nState machine Life for a Run:\n  - states: Idle (initial), Busy\n  - on start with n (integer from 0 to 9), Idle becomes Busy\n";
        let model = qed_model::tuml::parse(text).unwrap();
        let lowered = machines::lower(&model).unwrap();
        assert_eq!(lowered.enums[0].name, "Life");
        assert_eq!(lowered.classes[0].attrs[1].name, "life");
        let meta = Meta::new(&lowered).unwrap();
        let rust = meta.rust_machines().unwrap();
        assert!(
            rust.contains("pub fn start(&mut self, n: i64) -> bool"),
            "{rust}"
        );
        assert!(rust.contains("if !(0..=9).contains(n)"), "{rust}");
        let lean = meta.lean_machines().unwrap();
        assert!(
            lean.contains("def Run.start (x : Run) (n : Int) : Option Run"),
            "{lean}"
        );
        let text = format!("{text}  - on start with m (integer from 0 to 5), Busy becomes Idle\n");
        let model = qed_model::tuml::parse(&text).unwrap();
        let lowered = machines::lower(&model).unwrap();
        match Meta::new(&lowered).unwrap().rust_machines() {
            Err(CartridgeError::Unsupported { reason, .. }) => {
                assert!(reason.contains("different parameters"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A scenario is a test of the methods made from its machine: what is
    /// given, each event with its values, and what must hold after it. Time
    /// that passes, and a class without states, are refused.
    #[test]
    fn scenarios_are_tests_of_the_generated_process() {
        let text = "Model M, version 1.\n\nA Run has:\n  - count: integer from 0 to 9, initially 0\n\nState machine Life for a Run:\n  - states: Idle (initial), Busy\n  - on start with n (integer from 1 to 9), Idle becomes Busy, then set the count to the n\n\nRequirement \"R-1 busy\".\n> It starts.\n\nScenario \"it starts once\" for a Run, checking \"R-1 busy\":\n> Once only.\n  - given the count is equal to 2\n  - on start with 3 as the n, then it is Busy and the count is equal to 3\n  - on start with 4 as the n, then it is refused\n\nScenario \"it just starts\" for a Run:\n  - on start with 1 as the n\n";
        let lowered = machines::lower(&qed_model::tuml::parse(text).unwrap()).unwrap();
        let rust = Meta::new(&lowered).unwrap().rust_scenarios().unwrap();
        for line in [
            "    /// Scenario \"it starts once\".\n    /// Once only.\n    ///\n    /// Checks \"R-1 busy\".\n    #[test]\n    fn it_starts_once() {\n",
            "        let mut it = Run {\n            count: 2,\n            ..Run::initial()\n        };\n",
            "        assert!(it.start(3), \"step 1, start: accepted\");\n        assert_eq!(it.life, Life::Busy, \"step 1, start\");\n        assert!(it.count == 3, \"step 1, start: {it:?}\");\n",
            "        let before = it.clone();\n        assert!(!it.start(4), \"step 2, start: refused\");\n        assert_eq!(it, before, \"step 2, start: nothing changes\");\n",
            "    fn it_just_starts() {\n        let mut it = Run::initial();\n        assert!(it.start(1), \"step 1, start: accepted\");\n    }\n",
        ] {
            assert!(rust.contains(line), "{line}\n{rust}");
        }
        let refused = |change: fn(&mut Model)| {
            let mut model = lowered.clone();
            change(&mut model);
            match Meta::new(&model).unwrap().rust_scenarios() {
                Err(CartridgeError::Unsupported { reason, .. }) => reason,
                other => panic!("{other:?}"),
            }
        };
        let time = refused(|m| m.scenarios[0].steps[0].after = Some(1000));
        assert!(time.contains("time that passes"), "{time}");
        let states = refused(|m| m.classes[0].statemachine = None);
        assert!(states.contains("a class without states"), "{states}");
        let none = "Model M, version 1.\n\nA Run has:\n  - count: integer\n";
        let model = qed_model::tuml::parse(none).unwrap();
        assert_eq!(Meta::new(&model).unwrap().rust_scenarios().unwrap(), "");
    }

    /// Queries the self cartridge does not generate yet are refused with
    /// the reason, never dropped.
    #[test]
    fn queries_it_cannot_generate_are_refused() {
        let base = "Model M, version 1.\n\nA Part has:\n  - name: text\n  - stock: integer\n\nA Bin has:\n  - parts: list of Part\n\n";
        let refused = |query: &str| {
            let model = qed_model::tuml::parse(&format!("{base}{query}")).unwrap();
            let meta = Meta::new(&model).unwrap();
            match meta.rust_queries() {
                Err(CartridgeError::Unsupported { reason, .. }) => reason,
                other => panic!("{other:?}"),
            }
        };
        assert!(refused("Query all:\n  each Part.\n").contains("no stored objects"));
        // A parameter that is an object is not generated yet.
        let model = qed_model::tuml::parse(&format!(
            "{base}Query same for a Bin with p (Part):\n  each part of the parts such that the stock of the part is equal to the stock of the p.\n"
        ));
        if let Ok(model) = model {
            let meta = Meta::new(&model).unwrap();
            assert!(meta.rust_queries().is_err());
        }
        // Parameters with a range give no answer outside it.
        let model = qed_model::tuml::parse(&format!(
            "{base}Query low for a Bin with n (integer from 0 to 9):\n  each part of the parts such that the stock of the part is less than the n, ordered by the stock, highest first.\n"
        ))
        .unwrap();
        let rust = Meta::new(&model).unwrap().rust_queries().unwrap();
        assert!(
            rust.contains("pub fn low(&self, n: i64) -> Option<Vec<&Part>>"),
            "{rust}"
        );
        assert!(rust.contains("if !(0..=9).contains(n)"), "{rust}");
        assert!(
            rust.contains("answers.sort_by_key(|a| std::cmp::Reverse(a.stock));"),
            "{rust}"
        );
        let lean = Meta::new(&model).unwrap().lean_queries().unwrap();
        assert!(lean.contains("theorem Bin.low_sorted"), "{lean}");
        let model = qed_model::tuml::parse(&format!(
            "{base}Query empty for a Bin:\n  each part of the parts such that the stock of the part is equal to 0.\n"
        ))
        .unwrap();
        let rust = Meta::new(&model).unwrap().rust_queries().unwrap();
        assert!(rust.contains("pub fn empty(&self) -> Vec<&Part>"), "{rust}");
        assert!(rust.contains("filter(|&part| part.stock == 0)"), "{rust}");
    }
}
