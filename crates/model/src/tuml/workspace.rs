//! Models that use models (step 32a): `Model Orders, version 1, uses
//! Catalog.` finds the model named `Catalog` among the `.tuml` files of the
//! same directory, and brings its enumerations and classes into scope (with
//! those of the models it uses in turn). A used model that is not found
//! brings nothing: a type of it is then an unknown type.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ir::Model;

/// The name a `.tuml` text declares (`Model NAME, …`), read from its first
/// line that is not empty.
pub fn declared_name(text: &str) -> Option<String> {
    let line = text.lines().find(|l| !l.trim().is_empty())?;
    let rest = line.trim().strip_prefix("Model ")?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The models qed brings itself, each with its text: a model may use one
/// though no file beside it declares it; a file that does is taken instead.
const SHIPPED: &[(&str, &str)] = &[
    (
        "Application",
        include_str!("../../../../model/self/application.tuml"),
    ),
    (
        "Ownership",
        include_str!("../../../../model/self/ownership.tuml"),
    ),
];

/// The text of a model that qed brings itself.
pub fn shipped(name: &str) -> Option<&'static str> {
    SHIPPED.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// The models of a directory, or of a set of named texts: each name with the
/// first file (in sorted order) that declares it, and the names declared by
/// two files, with the error to give when a model uses one of them.
#[derive(Debug, Clone, Default)]
pub struct Directory {
    pub models: BTreeMap<String, PathBuf>,
    pub ambiguous: BTreeMap<String, String>,
    /// The text of each model, by its name.
    texts: BTreeMap<String, String>,
}

impl Directory {
    /// The models of these texts, each with the file it stands for; no file
    /// is read. A text that declares no model is passed over.
    pub fn of_texts(texts: impl IntoIterator<Item = (PathBuf, String)>) -> Directory {
        let mut texts: Vec<(PathBuf, String)> = texts.into_iter().collect();
        texts.sort();
        let mut out = Directory::default();
        for (p, text) in texts {
            let Some(name) = declared_name(&text) else {
                continue;
            };
            if let Some(other) = out.models.get(&name) {
                let why = format!(
                    "{} and {} both declare the model {name}",
                    other.display(),
                    p.display()
                );
                out.ambiguous.insert(name, why);
            } else {
                out.models.insert(name.clone(), p);
                out.texts.insert(name, text);
            }
        }
        out
    }

    /// The text of the model of that name.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.texts.get(name).map(String::as_str)
    }

    /// Parse one of these models, with those it uses in scope.
    pub fn parse(&self, name: &str) -> Result<Model, String> {
        let (Some(file), Some(text)) = (self.models.get(name), self.text(name)) else {
            return Err(format!("no model {name}"));
        };
        parse_among(self, file, text)
    }
}

/// The models of a directory, by name.
pub fn models_in(dir: &Path) -> Directory {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Directory::default();
    };
    Directory::of_texts(
        entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
            .filter_map(|p| std::fs::read_to_string(&p).ok().map(|t| (p, t))),
    )
}

/// The models a model file uses, directly or through others, in the order
/// they depend on each other (a used model before its users).
///
/// Models may use each other in a cycle (the assembly gate warns,
/// `A.Cycle`): a metamodel split in packages refers back by reference
/// (an `Expr` names its `Attribute` by id). The models of a cycle are read
/// together, in passes: their type names first, then the attributes of
/// their classes, then everything, twice, so that rules and derived values
/// of one see those of the others. The result does not depend on the order
/// of files.
pub fn used_models(file: &Path) -> Result<Vec<Model>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    used_models_of(file, text)
}

/// The models a model of the directory of `file` uses, read from `text`
/// (a model's text, or only its first sentence): for a patch that adds
/// uses (`Use House.`) before the file has them.
pub fn used_models_of(file: &Path, text: String) -> Result<Vec<Model>, String> {
    used_models_from(text, || {
        models_in(
            file.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
    })
}

/// The models a model uses, read from `text`, among those of `directory`,
/// which is asked for only when the model uses some.
pub fn used_models_from(
    text: String,
    directory: impl FnOnce() -> Directory,
) -> Result<Vec<Model>, String> {
    if uses_of(&text).is_empty() {
        return Ok(Vec::new());
    }
    used_models_among(&directory(), text)
}

/// [`used_models_from`] with the directory already read.
pub fn used_models_among(directory: &Directory, text: String) -> Result<Vec<Model>, String> {
    let known = &directory.models;
    let me = declared_name(&text).unwrap_or_default();
    // The models reachable from this one, with their texts and uses.
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
    texts.insert(me.clone(), text);
    let mut todo = vec![me.clone()];
    while let Some(n) = todo.pop() {
        let uses: Vec<String> = uses_of(&texts[&n])
            .into_iter()
            .filter(|u| known.contains_key(u) || texts.contains_key(u) || shipped(u).is_some())
            .collect();
        for u in &uses {
            if let Some(why) = directory.ambiguous.get(u) {
                return Err(why.clone());
            }
            if !texts.contains_key(u) {
                let text = directory.text(u).or_else(|| shipped(u));
                texts.insert(u.clone(), text.unwrap_or_default().to_string());
                todo.push(u.clone());
            }
        }
        edges.insert(n, uses);
    }
    let mut done: BTreeMap<String, Model> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for group in components(&edges) {
        // Every model the group reaches outside itself, already read.
        let outside: Vec<Model> = order.iter().map(|n| done[n].clone()).collect();
        if group.len() == 1 && !edges[&group[0]].contains(&group[0]) {
            let n = &group[0];
            if *n != me {
                let m = super::parse_with(&texts[n], &outside).map_err(|e| at(known, n, e))?;
                done.insert(n.clone(), m);
                order.push(n.clone());
            }
            continue;
        }
        let docs: BTreeMap<&String, super::syntax::Document> = group
            .iter()
            .map(|n| {
                let tokens = super::lexer::tokenize(&texts[n]).map_err(|e| at(known, n, e))?;
                Ok((
                    n,
                    super::syntax::parse(&tokens).map_err(|e| at(known, n, e))?,
                ))
            })
            .collect::<Result<_, String>>()?;
        let pass = |keep: fn(&super::syntax::Decl) -> Option<super::syntax::Decl>,
                    others: &BTreeMap<String, Model>|
         -> Result<BTreeMap<String, Model>, String> {
            let mut out = BTreeMap::new();
            for n in &group {
                let mut doc = docs[n].clone();
                doc.decls = doc.decls.iter().filter_map(keep).collect();
                let mut used = outside.clone();
                used.extend(
                    group
                        .iter()
                        .filter(|o| *o != n)
                        .filter_map(|o| others.get(o).cloned()),
                );
                let m = super::resolve::resolve_all_with(&doc, &used)
                    .map_err(|mut e| at(known, n, e.remove(0)))?;
                out.insert(n.clone(), m);
            }
            Ok(out)
        };
        use super::syntax::Decl;
        let names = pass(
            |d| match d {
                Decl::Enum { .. } | Decl::Format { .. } | Decl::TextMaximum { .. } => {
                    Some(d.clone())
                }
                Decl::Class {
                    name,
                    synonyms,
                    is_abstract,
                    superclass,
                    description,
                    owners,
                    ..
                } => Some(Decl::Class {
                    name: name.clone(),
                    synonyms: synonyms.clone(),
                    is_abstract: *is_abstract,
                    superclass: superclass.clone(),
                    attrs: Vec::new(),
                    description: description.clone(),
                    owners: owners.clone(),
                }),
                _ => None,
            },
            &BTreeMap::new(),
        )?;
        let shapes = pass(
            |d| {
                matches!(
                    d,
                    Decl::Enum { .. }
                        | Decl::Class { .. }
                        | Decl::Format { .. }
                        | Decl::TextMaximum { .. }
                )
                .then(|| d.clone())
            },
            &names,
        )?;
        let first = pass(|d| Some(d.clone()), &shapes)?;
        let full = pass(|d| Some(d.clone()), &first)?;
        for n in group {
            if n != me {
                done.insert(n.clone(), full[&n].clone());
                order.push(n);
            }
        }
    }
    Ok(order.into_iter().map(|n| done[&n].clone()).collect())
}

fn at(known: &BTreeMap<String, PathBuf>, name: &str, e: impl std::fmt::Display) -> String {
    match known.get(name) {
        Some(f) => format!("{}: {e}", f.display()),
        None => format!("{name}: {e}"),
    }
}

/// The strongly connected components of the uses graph, each sorted by
/// name, a component after those it uses (Tarjan's algorithm, from the
/// names in sorted order: deterministic).
fn components(edges: &BTreeMap<String, Vec<String>>) -> Vec<Vec<String>> {
    struct T<'a> {
        edges: &'a BTreeMap<String, Vec<String>>,
        index: BTreeMap<&'a str, usize>,
        low: BTreeMap<&'a str, usize>,
        stack: Vec<&'a str>,
        on: std::collections::BTreeSet<&'a str>,
        out: Vec<Vec<String>>,
    }
    impl<'a> T<'a> {
        fn visit(&mut self, v: &'a str) {
            let i = self.index.len();
            self.index.insert(v, i);
            self.low.insert(v, i);
            self.stack.push(v);
            self.on.insert(v);
            let mut next: Vec<&'a str> = self.edges[v].iter().map(String::as_str).collect();
            next.sort_unstable();
            for w in next {
                if !self.index.contains_key(w) {
                    self.visit(w);
                    let l = self.low[v].min(self.low[w]);
                    self.low.insert(v, l);
                } else if self.on.contains(w) {
                    let l = self.low[v].min(self.index[w]);
                    self.low.insert(v, l);
                }
            }
            if self.low[v] == self.index[v] {
                let mut group = Vec::new();
                loop {
                    let w = self.stack.pop().expect("on the stack");
                    self.on.remove(w);
                    group.push(w.to_string());
                    if w == v {
                        break;
                    }
                }
                group.sort();
                self.out.push(group);
            }
        }
    }
    let mut t = T {
        edges,
        index: BTreeMap::new(),
        low: BTreeMap::new(),
        stack: Vec::new(),
        on: std::collections::BTreeSet::new(),
        out: Vec::new(),
    };
    for v in edges.keys() {
        if !t.index.contains_key(v.as_str()) {
            t.visit(v);
        }
    }
    t.out
}

/// The models a patch adds to the uses of its model (`Use House.`).
pub fn patch_uses(patch_text: &str) -> Vec<String> {
    let Ok(tokens) = super::lexer::tokenize_in(patch_text, true) else {
        return Vec::new();
    };
    let Ok(patch) = super::syntax::parse_patch(&tokens) else {
        return Vec::new();
    };
    patch
        .ops
        .iter()
        .flat_map(|o| match o {
            super::syntax::Op::Use(names) => names.iter().map(|n| n.text.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// The names after `uses` in a model's first sentence.
pub fn uses_of(text: &str) -> Vec<String> {
    let Ok(tokens) = super::lexer::tokenize(text) else {
        return Vec::new();
    };
    match super::syntax::parse_recovering(&tokens) {
        (Some(doc), _) => doc.uses.iter().map(|u| u.text.clone()).collect(),
        _ => Vec::new(),
    }
}

/// Parse a model file with the models it uses in scope.
pub fn parse_file(file: &Path) -> Result<Model, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let used = used_models_of(file, text.clone())?;
    parse_used(file, &text, &used)
}

/// Parse the model in `text`, called `file` in errors, with the models of
/// `directory` it uses in scope.
pub fn parse_among(directory: &Directory, file: &Path, text: &str) -> Result<Model, String> {
    let used = used_models_among(directory, text.to_string())?;
    parse_used(file, text, &used)
}

fn parse_used(file: &Path, text: &str, used: &[Model]) -> Result<Model, String> {
    let model = super::parse_with(text, used).map_err(|e| format!("{}: {e}", file.display()))?;
    forward_declarations_hold(&model, used).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(model)
}

/// Every type a model names as defined in another (`An Attribute is
/// defined in Qed.`) is a class of that model, when that model is among
/// those read together.
pub fn forward_declarations_hold(model: &Model, used: &[Model]) -> Result<(), String> {
    let all: Vec<&Model> = used.iter().chain(std::iter::once(model)).collect();
    for m in &all {
        for d in &m.declared {
            let Some(owner) = &d.model else { continue };
            if let Some(o) = all.iter().find(|o| o.name == *owner)
                && !o.classes.iter().any(|c| c.name == d.code)
            {
                return Err(format!(
                    "{} says {} is defined in {owner}, but {owner} declares no class {}",
                    m.name, d.code, d.code
                ));
            }
        }
    }
    Ok(())
}

/// The model with the classes and enumerations of the models it uses, as
/// the gate reads it: references into a used model resolve (each used model
/// passes the gate on its own).
pub fn compose(model: &Model, used: &[Model]) -> Model {
    // The model's own elements first (its first class stays its root, as
    // transformations read it), then those of the used models in order.
    fn join<T: Clone>(used: &[Model], own: &mut Vec<T>, part: fn(&Model) -> &Vec<T>) {
        own.extend(used.iter().flat_map(|m| part(m).clone()));
    }
    let mut out = model.clone();
    // Their text maximum is not this model's: their lengths are stated.
    let used: Vec<Model> = used
        .iter()
        .cloned()
        .map(|mut m| {
            m.classes.iter_mut().for_each(crate::kinds::state_lengths);
            let operations = m.operations.iter_mut();
            operations
                .flat_map(|o| o.params.iter_mut().chain([&mut o.result]))
                .chain(m.queries.iter_mut().flat_map(|q| &mut q.params))
                .for_each(crate::kinds::state_length);
            m
        })
        .collect();
    let used = &used[..];
    // A type named before it is known is replaced by the class itself.
    let present: std::collections::BTreeSet<String> = used
        .iter()
        .chain(std::iter::once(model))
        .flat_map(|m| m.classes.iter().map(|c| c.name.clone()))
        .collect();
    out.declared
        .retain(|d| d.model.is_none() || !present.contains(&d.code));
    join(used, &mut out.enums, |m| &m.enums);
    // A kind shipped with qed is one, however many models name it.
    for f in used.iter().flat_map(|m| &m.formats) {
        if !f.shipped || !out.formats.iter().any(|o| o.id == f.id) {
            out.formats.push(f.clone());
        }
    }
    join(used, &mut out.classes, |m| &m.classes);
    join(used, &mut out.associations, |m| &m.associations);
    join(used, &mut out.operations, |m| &m.operations);
    join(used, &mut out.queries, |m| &m.queries);
    join(used, &mut out.requirements, |m| &m.requirements);
    join(used, &mut out.declared, |m| &m.declared);
    join(used, &mut out.instances, |m| &m.instances);
    join(used, &mut out.preferences, |m| &m.preferences);
    out.declared
        .retain(|d| d.model.is_none() || !present.contains(&d.code));
    out
}
