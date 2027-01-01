//! The JSON Schema of an answer that holds a patch as data (step 63a), for
//! services that hold an LLM to a schema and to nothing else. It is made
//! from the metamodel of patches (`model/self/patches.tuml`): its classes,
//! multiplicities and descriptions, the words their printing grammar gives
//! an attribute, and, with a vocabulary, the names of one model as the
//! exported patch grammar lists them.
//!
//! Only what every service enforces is used: no `$ref`, `oneOf` or `allOf`,
//! no bound on a number, `minItems` of 1 at most, every property required
//! (`null` when there is none) and no other allowed. The properties are in
//! the order of the model, which is the order an LLM writes them in.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{G, Start, rules};
use crate::grammars::Term;
use crate::ir::{Attribute, Class, Model, PrimType, TypeRef};

/// Services refuse a schema with too many names to choose from: an
/// attribute with more is any text, and the patch is checked as always.
const NAMES: usize = 250;

/// A JSON value whose keys keep their order.
#[derive(Clone)]
enum Json {
    Plain(serde_json::Value),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn text(t: &str) -> Json {
    Json::Plain(t.into())
}

fn object(keys: Vec<(&str, Json)>) -> Json {
    Json::Object(keys.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

impl Json {
    fn with(mut self, key: &str, value: Json) -> Json {
        if let Json::Object(keys) = &mut self {
            keys.push((key.into(), value));
        }
        self
    }

    fn write(&self, margin: usize, out: &mut String) {
        let (open, close, items): (_, _, Vec<(Option<&str>, &Json)>) = match self {
            Json::Plain(v) => {
                let _ = write!(out, "{v}");
                return;
            }
            Json::List(l) => ('[', ']', l.iter().map(|v| (None, v)).collect()),
            Json::Object(o) => ('{', '}', o.iter().map(|(k, v)| (Some(&**k), v)).collect()),
        };
        out.push(open);
        let flat = items
            .iter()
            .all(|(k, v)| k.is_none() && matches!(v, Json::Plain(_)));
        for (i, (key, value)) in items.iter().enumerate() {
            match (i, flat) {
                (0, true) => {}
                (_, true) => out.push_str(", "),
                (_, false) => {
                    let comma = if i == 0 { "" } else { "," };
                    let _ = write!(out, "{comma}\n{:1$}", "", margin + 2);
                }
            }
            if let Some(k) = key {
                let _ = write!(out, "{}: ", serde_json::Value::from(*k));
            }
            value.write(margin + 2, out);
        }
        if !flat {
            let _ = write!(out, "\n{:1$}", "", margin);
        }
        out.push(close);
    }
}

/// The JSON Schema of an answer that holds a patch as data; with a
/// vocabulary, for that model: its name, its version and its names.
pub fn json_schema(vocabulary: Option<&Model>) -> String {
    let metamodel = crate::metamodels::patches();
    let grammar = super::printing::parse_ebnf(
        "patch.print",
        include_str!("../../../../model/grammar/patch.print.ebnf"),
    )
    .expect("the printing grammar of patches reads");
    let mut words = BTreeMap::new();
    for rule in &grammar.rules {
        assigned(&rule.body, None, &mut words);
    }
    // An attribute that some place reads as other than a word is free.
    let words = words
        .into_iter()
        .filter_map(|(k, v)| Some((k, v?)))
        .collect();
    let schema = Schema {
        metamodel,
        words,
        names: vocabulary.map(Names::of),
    };
    let mut out = String::new();
    schema.class(schema.named("Reply")).write(0, &mut out);
    out.push('\n');
    out
}

/// The words a grammar gives each attribute of a kind, by kind and
/// attribute; `None` when it reads something else there too.
type Words = BTreeMap<(String, String), Option<Vec<String>>>;

/// Collects them from a term, in alternatives of the kind `kind`.
fn assigned(term: &Term, kind: Option<&str>, out: &mut Words) {
    match term {
        Term::Sequence { items } => {
            let own = items.iter().find_map(|t| match t {
                Term::Case { kind } => Some(kind.as_str()),
                _ => None,
            });
            items.iter().for_each(|t| assigned(t, own.or(kind), out));
        }
        Term::Assignment {
            attribute, term, ..
        } => {
            let all = out
                .entry((kind.unwrap_or_default().into(), attribute.clone()))
                .or_insert_with(|| Some(Vec::new()));
            match (&**term, all) {
                (Term::Literal { text }, Some(all)) => {
                    if !all.contains(text) {
                        all.push(text.clone());
                    }
                }
                // `what=ABSENT`: no value, which `optional` says.
                (Term::Lexeme { class }, _) if class == "ABSENT" => {}
                (_, all) => *all = None,
            }
        }
        other => other
            .children()
            .into_iter()
            .for_each(|t| assigned(t, kind, out)),
    }
}

/// The names of one model, as the patch grammar offers them.
struct Names {
    model: String,
    version: i64,
    instances: bool,
    /// The names what a rule derives begins with, up to a colon, by rule.
    rules: BTreeMap<&'static str, Vec<String>>,
}

impl Names {
    fn of(m: &Model) -> Names {
        let rules = rules(Start::Patch, Some(m)).into_iter();
        Names {
            model: m.name.clone(),
            version: m.version,
            instances: !m.instances.is_empty(),
            rules: rules
                .filter(|(n, _)| n.starts_with("remova"))
                .map(|(n, g)| {
                    let mut all = Vec::new();
                    let options = match g {
                        G::Alt(options) => options,
                        one => vec![one],
                    };
                    for o in &options {
                        let mut words = Vec::new();
                        head(o, &mut words);
                        let name = words.join(" ");
                        if !name.is_empty() && !all.contains(&name) {
                            all.push(name);
                        }
                    }
                    (n, all)
                })
                .collect(),
        }
    }

    /// The names of those rules, in their order.
    fn all(&self, rules: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in rules.iter().filter_map(|r| self.rules.get(r)).flatten() {
            if !out.contains(n) {
                out.push(n.clone());
            }
        }
        out
    }

    /// What the model has for an attribute, when that is all it may be.
    fn values(&self, kind: &str, attribute: &str) -> Option<Vec<serde_json::Value>> {
        let names = match (kind, attribute) {
            ("Patch", "model") => vec![self.model.clone()],
            ("Patch", "version") => return Some(vec![self.version.into()]),
            ("Removal", "name") => self.all(&[
                "removable",
                "removable_operation",
                "removable_query",
                "removable_requirement",
                "removable_scenario",
                "removable_examples",
            ]),
            ("RemovalOfItems", "target") => self.all(&["removal"]),
            ("Move", "names") | ("Refusal", "elements") => self.all(&["removable"]),
            _ => return None,
        };
        let few = (1..=NAMES).contains(&names.len());
        few.then(|| names.into_iter().map(Into::into).collect())
    }

    /// Whether the patch grammar offers that kind of operation for the
    /// model.
    fn offers(&self, kind: &str) -> bool {
        match kind {
            // Tools write it.
            "Original" => false,
            "Change" => self.instances,
            "RemovalOfItems" => self.rules.get("removal").is_some_and(|r| !r.is_empty()),
            _ => true,
        }
    }
}

/// The words a phrase begins with, up to a colon or a part that is no word.
fn head(g: &G, out: &mut Vec<String>) -> bool {
    match g {
        G::Lit(w) if w != ":" => {
            out.push(w.clone());
            true
        }
        G::Seq(items) => items.iter().all(|i| head(i, out)),
        _ => false,
    }
}

struct Schema<'a> {
    metamodel: &'a Model,
    words: BTreeMap<(String, String), Vec<String>>,
    names: Option<Names>,
}

impl Schema<'_> {
    fn named(&self, name: &str) -> &Class {
        let all = &self.metamodel.classes;
        all.iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("model/self/patches.tuml has a class {name}"))
    }

    /// An object of a class; for an abstract one, an object with one key,
    /// its kind.
    fn class(&self, c: &Class) -> Json {
        if !c.r#abstract {
            let properties = c
                .attrs
                .iter()
                .map(|a| (a.name.clone(), self.attribute(c, a)));
            return closed(properties.collect(), c.description.as_deref());
        }
        let kinds = self.metamodel.classes.iter().filter(|k| {
            k.superclass.as_ref() == Some(&c.name)
                && self.names.as_ref().is_none_or(|n| n.offers(&k.name))
        });
        let options = kinds.map(|k| closed(vec![(k.name.clone(), self.class(k))], None));
        object(vec![("anyOf", Json::List(options.collect()))])
    }

    fn attribute(&self, c: &Class, a: &Attribute) -> Json {
        let many = a.multiplicity.upper != Some(1);
        let optional = !many && a.multiplicity.lower == 0;
        let mut one = match &a.r#type {
            TypeRef::ClassTypeRef { target } => self.class(self.named(target)),
            TypeRef::PrimTypeRef { prim } => object(vec![(
                "type",
                text(match prim {
                    PrimType::Int => "integer",
                    PrimType::Bool => "boolean",
                    _ => "string",
                }),
            )]),
            TypeRef::EnumTypeRef { target } => {
                unreachable!("model/self/patches.tuml has no enumeration {target}")
            }
        };
        let simple = !matches!(a.r#type, TypeRef::ClassTypeRef { .. });
        let values = simple.then(|| self.values(c, a)).flatten();
        if let Some(values) = &values {
            let values = values.iter().cloned().map(Json::Plain).collect();
            one = one.with("enum", Json::List(values));
        }
        if optional {
            let null = object(vec![("type", text("null"))]);
            one = match (one, simple && values.is_none()) {
                (Json::Object(keys), true) => {
                    let kind = keys[0].1.clone();
                    object(vec![("type", Json::List(vec![kind, text("null")]))])
                }
                (one, _) => object(vec![("anyOf", Json::List(vec![one, null]))]),
            };
        }
        if many {
            one = object(vec![("type", text("array")), ("items", one)]);
            if a.multiplicity.lower > 0 {
                one = one.with("minItems", Json::Plain(1.into()));
            }
        }
        match &a.description {
            Some(d) => one.with("description", text(&joined(d))),
            None => one,
        }
    }

    /// All an attribute may be: the model's names, else the grammar's words.
    fn values(&self, c: &Class, a: &Attribute) -> Option<Vec<serde_json::Value>> {
        if let Some(v) = self.names.as_ref().and_then(|n| n.values(&c.name, &a.name)) {
            return Some(v);
        }
        let words = self.words.get(&(c.name.clone(), a.name.clone()))?;
        let words = words.iter().filter(|w| {
            // Only a model with operations has operations to remove.
            let rule = format!("removable_{w}");
            let names = self.names.as_ref();
            c.name != "Removal" || names.is_none_or(|n| n.rules.contains_key(rule.as_str()))
        });
        let words: Vec<serde_json::Value> = words.map(|w| w.as_str().into()).collect();
        (!words.is_empty()).then_some(words)
    }
}

/// An object with these properties, all required, and no other.
fn closed(properties: Vec<(String, Json)>, description: Option<&str>) -> Json {
    let required = properties.iter().map(|(n, _)| text(n)).collect();
    let mut keys = vec![("type", text("object"))];
    if let Some(d) = description {
        keys.push(("description", text(&joined(d))));
    }
    keys.push(("properties", Json::Object(properties)));
    keys.push(("required", Json::List(required)));
    keys.push(("additionalProperties", Json::Plain(false.into())));
    object(keys)
}

/// A description on one line.
fn joined(description: &str) -> String {
    let lines: Vec<&str> = description.lines().map(str::trim).collect();
    lines.join(" ")
}
