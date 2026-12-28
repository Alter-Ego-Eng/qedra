//! The interpreter of model transformations (step 21): a transformation in
//! controlled natural language (`qed_model::tuml::transformation`) run on
//! instances of its source metamodels, read as canonical JSON, giving an
//! instance of its target metamodel, as canonical JSON.
//!
//! The metamodels guide everything: the class of every value is known from
//! the attribute it is read from, an abstract class's variants from their
//! tags, and an object's attributes from its class. Nothing is guessed: a
//! name that is neither an attribute nor a derived attribute of the object's
//! class, a mapping that does not exist, or a value of the wrong shape is an
//! error naming the mapping and the item. Deterministic: lists keep their
//! order, and nothing depends on hashing.

use std::collections::BTreeMap;

use qed_model::ir::{AttrKind, Attribute, Class, Model, PrimType, TypeRef};
use qed_model::transformation::{Derived, Mapping, Refusal, Relation, Term, Transformation};
use qed_model::tuml::names::words;
use qed_model::tuml::transformation::variable;
use serde_json::{Map, Value};

mod check;
mod lookup;
mod make;
pub mod port;

pub use port::{Stopped, run, run_entry, run_or_refuse};
mod refuse;
mod text;
pub mod tuml;
mod using;

pub use using::{built_in, shipped, using};

use check::check_names;
use make::join;
use refuse::{Refused, check_output};

static NULL: Value = Value::Null;

/// A metamodel class, by the index of its metamodel and its name.
type ClassRef<'a> = (usize, &'a str);

/// A value during a run.
#[derive(Debug, Clone)]
enum V<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
    /// An object of an input: its metamodel, its concrete class, its fields
    /// (`Null` for a variant without fields).
    Obj(usize, &'a str, &'a Value),
    List(Vec<V<'a>>),
    /// An object made by a mapping, of that target class.
    Made(&'a str, Value),
}

impl PartialEq for V<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (V::Null, V::Null) => true,
            (V::Bool(a), V::Bool(b)) => a == b,
            (V::Int(a), V::Int(b)) => a == b,
            (V::Text(a), V::Text(b)) => a == b,
            (V::Obj(m, c, a), V::Obj(n, d, b)) => m == n && c == d && std::ptr::eq(*a, *b),
            (V::List(a), V::List(b)) => a == b,
            (V::Made(c, a), V::Made(d, b)) => c == d && a == b,
            _ => false,
        }
    }
}

fn shape(v: &V<'_>) -> &'static str {
    match v {
        V::Null => "nothing",
        V::Bool(_) => "a truth value",
        V::Int(_) => "a number",
        V::Text(_) => "a text",
        V::Obj(..) | V::Made(..) => "an object",
        V::List(_) => "a list",
    }
}

struct Run<'a> {
    t: &'a Transformation,
    /// The source metamodels, then the target metamodel.
    models: Vec<&'a Model>,
    /// The classes of each of `models`, by name: looked up at every step,
    /// never searched for.
    classes: Vec<lookup::Classes<'a>>,
    /// Objects with an id, by metamodel, class (and every superclass) and id.
    ids: BTreeMap<(usize, &'a str), BTreeMap<String, V<'a>>>,
    /// How deep derived attributes are evaluated within one another: a
    /// derived attribute may call itself (the superclass chain), and a
    /// cycle stops at [`DEPTH`] with an error rather than overflowing.
    depth: std::cell::Cell<usize>,
    /// The deepest `depth` has been, for the contract (`port`).
    deepest: std::cell::Cell<usize>,
    /// The derived attributes computed so far.
    derived: lookup::Derived<'a>,
    /// The objects within those looked through so far.
    inside: lookup::Inside<'a>,
    /// The names written by a naming convention so far.
    names: lookup::Names,
    /// The inputs, named by their class (`the model`, `the profile`)
    /// wherever no nearer name hides them; in the check of the output, the
    /// output too (`the platform`).
    globals: Scope<'a>,
    /// What the texts and lists made so far take, in bytes, about.
    made: std::cell::Cell<usize>,
}

/// The most a run may make, in bytes, about: a derived attribute that joins
/// a value with itself doubles it at each of [`DEPTH`] levels.
const MOST: usize = 2 << 30;

/// The deepest derived attributes may call one another: a choice of forty
/// cases, or a sum of sixty values, takes a few for each.
pub const DEPTH: usize = 256;

type Scope<'a> = Vec<(String, V<'a>)>;

/// Check a transformation against its metamodels: they are the ones it
/// names, the classes it names exist, and every mapping sets every
/// attribute of the class it makes, once.
pub fn check(t: &Transformation, sources: &[&Model], target: &Model) -> Result<(), String> {
    check_names(&prepare(t, sources, target)?)
}

fn prepare<'a>(
    t: &'a Transformation,
    sources: &[&'a Model],
    target: &'a Model,
) -> Result<Run<'a>, String> {
    if sources.len() != t.sources.len() {
        return Err(format!(
            "{} reads {} metamodels ({}): give each",
            t.name,
            t.sources.len(),
            t.sources.join(", ")
        ));
    }
    for (name, m) in t.sources.iter().zip(sources) {
        if &m.name != name {
            return Err(format!("expected the metamodel {name}, given {}", m.name));
        }
    }
    if let Some(name) = &t.target
        && target.name != *name
    {
        return Err(format!(
            "expected the target metamodel {name}, given {}",
            target.name
        ));
    }
    if !t.uses.is_empty() {
        return Err(format!(
            "{} uses {}: give them (`qed_transform::using`)",
            t.name,
            t.uses.join(" and ")
        ));
    }
    let mut models = sources.to_vec();
    models.push(target);
    Ok(Run {
        t,
        classes: lookup::classes(&models),
        models,
        ids: BTreeMap::new(),
        depth: std::cell::Cell::new(0),
        deepest: std::cell::Cell::new(0),
        derived: lookup::Derived::default(),
        inside: lookup::Inside::default(),
        names: lookup::Names::default(),
        globals: Vec::new(),
        made: std::cell::Cell::new(0),
    })
}

/// Run on the caller's thread, noting in `facts` what the contract reads.
fn run_here(
    t: &Transformation,
    entry: Option<&str>,
    sources: &[&Model],
    target: &Model,
    inputs: &[Value],
    facts: &mut port::Facts,
) -> Result<Value, String> {
    if inputs.len() != t.sources.len() {
        return Err(format!(
            "{} reads {} inputs ({}): give one instance of each",
            t.name,
            t.sources.len(),
            t.sources.join(", ")
        ));
    }
    let mut r = prepare(t, sources, target)?;
    check_names(&r)?;
    let (mut roots, mut objects) = (Vec::new(), Vec::new());
    for (k, input) in inputs.iter().enumerate() {
        let root = r.models[k]
            .classes
            .first()
            .ok_or_else(|| format!("the metamodel {} has no class", r.models[k].name))?;
        let v = r.object(k, &root.name, input)?;
        objects.push(r.index(&v)?);
        r.globals.push((variable(&root.name), v.clone()));
        roots.push(v);
    }
    let mut refused = Vec::new();
    let mut on_output = Vec::new();
    for f in &t.refusals {
        match r.refused_class(f)? {
            Refused::Source(k, class) => refused.extend(r.refusals(f, class, &objects[k])?),
            Refused::Target => on_output.push(f),
        }
    }
    let entry = match entry {
        None => t
            .mappings
            .first()
            .ok_or_else(|| format!("{} has no mapping", t.name))?,
        Some(l) => t
            .mappings
            .iter()
            .find(|m| m.label.as_deref() == Some(l))
            .ok_or_else(|| format!("{} has no mapping labelled \"the {}\"", t.name, words(l)))?,
    };
    // The entry makes the output from the first input, or from every input
    // when it names a source for each (`Make a Platform from a Model and a
    // Profile:`).
    let args = if entry.sources.len() == roots.len() {
        roots.clone()
    } else {
        vec![roots[0].clone()]
    };
    let made = r.make(entry, &args);
    facts.depth = r.deepest.get();
    let output = match made {
        Ok(V::Made(class, v)) => {
            facts.made = Some(class.to_string());
            v
        }
        // The inputs are refused: what they would give does not matter.
        _ if !refused.is_empty() => {
            facts.refusals = refused.clone();
            return Err(refused.join("\n"));
        }
        Ok(other) => return Err(format!("the entry mapping made {}", shape(&other))),
        Err(e) => return Err(e),
    };
    refused.extend(check_output(t, target, &on_output, &output)?);
    facts.refusals = refused.clone();
    if refused.is_empty() {
        Ok(output)
    } else {
        Err(refused.join("\n"))
    }
}

impl<'a> Run<'a> {
    fn class(&self, model: usize, name: &str) -> Option<&'a Class> {
        self.classes[model].get(name)
    }

    /// A class named in the transformation: in the first source metamodel
    /// that defines it.
    fn source_class(&self, name: &str) -> Result<ClassRef<'a>, String> {
        self.source_class_in(name, None)
    }

    /// A class of a mapping's source: in the metamodel it names, or in the
    /// first that defines it.
    fn source_class_in(&self, name: &str, model: Option<&str>) -> Result<ClassRef<'a>, String> {
        if let Some(model) = model {
            let k = self
                .t
                .sources
                .iter()
                .position(|s| s == model)
                .ok_or_else(|| format!("{model} is not a source of {}", self.t.name))?;
            return self
                .class(k, name)
                .map(|c| (k, c.name.as_str()))
                .ok_or_else(|| format!("no class {name} in {model}"));
        }
        (0..self.t.sources.len())
            .find_map(|k| self.class(k, name).map(|c| (k, c.name.as_str())))
            .ok_or_else(|| format!("no class {name} in {}", self.t.sources.join(" or ")))
    }

    /// The attributes of a class, its superclasses' first.
    fn attrs(&self, model: usize, c: &'a Class) -> &[&'a Attribute] {
        self.classes[model].attrs(c)
    }

    /// The class `c` is a kind of, if any.
    fn superclass(&self, model: usize, c: &Class) -> Option<&'a Class> {
        self.classes[model].superclass(c)
    }

    /// Whether `class` is `of`, or one of its kinds.
    fn is_a(&self, model: usize, class: &str, of: &str) -> bool {
        let mut c = self.class(model, class);
        while let Some(x) = c {
            if x.name == of {
                return true;
            }
            c = self.superclass(model, x);
        }
        false
    }

    /// An object of a class read from JSON: an abstract class's value is
    /// tagged with its variant.
    fn object(&self, model: usize, class: &str, v: &'a Value) -> Result<V<'a>, String> {
        let c = self
            .class(model, class)
            .ok_or_else(|| format!("{} defines no class {class}", self.models[model].name))?;
        if !c.r#abstract {
            return Ok(V::Obj(model, c.name.as_str(), v));
        }
        let (tag, fields) = match v {
            Value::String(tag) => (tag.as_str(), &NULL),
            Value::Object(o) if o.len() == 1 => {
                let (tag, fields) = o.iter().next().expect("one entry");
                (tag.as_str(), fields)
            }
            _ => return Err(format!("expected a kind of {class}, found {v}")),
        };
        let variant = self
            .class(model, tag)
            .filter(|x| self.is_a(model, &x.name, class))
            .ok_or_else(|| format!("{tag} is not a kind of {class}"))?;
        Ok(V::Obj(model, variant.name.as_str(), fields))
    }

    /// The value of an attribute, typed by the metamodel.
    fn field(&self, model: usize, a: &'a Attribute, v: &'a Value) -> Result<V<'a>, String> {
        let one = |x: &'a Value| -> Result<V<'a>, String> {
            if a.kind == AttrKind::Ref {
                return Ok(match x {
                    Value::String(s) => V::Text(s.clone()),
                    _ => V::Null,
                });
            }
            Ok(match (&a.r#type, x) {
                (_, Value::Null) => V::Null,
                (
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Bool,
                    },
                    Value::Bool(b),
                ) => V::Bool(*b),
                (
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    },
                    Value::Number(n),
                ) => V::Int(
                    n.as_i64()
                        .ok_or_else(|| format!("{n} is not a whole number"))?,
                ),
                (TypeRef::PrimTypeRef { .. } | TypeRef::EnumTypeRef { .. }, Value::String(s)) => {
                    V::Text(s.clone())
                }
                (TypeRef::ClassTypeRef { target }, x) => self.object(model, target, x)?,
                (_, x) => return Err(format!("{}: unexpected value {x}", a.name)),
            })
        };
        if a.multiplicity.upper == Some(1) {
            one(v)
        } else {
            match v {
                Value::Array(items) => {
                    Ok(V::List(items.iter().map(one).collect::<Result<_, _>>()?))
                }
                Value::Null => Ok(V::List(Vec::new())),
                other => Err(format!("{}: expected a list, found {other}", a.name)),
            }
        }
    }

    /// Every object contained in a value, at any depth, the value included,
    /// in document order.
    fn within(&self, v: &V<'a>, out: &mut Vec<V<'a>>) -> Result<(), String> {
        match v {
            V::List(items) => {
                for i in items {
                    self.within(i, out)?;
                }
            }
            V::Obj(m, class, fields) => {
                out.push(v.clone());
                let c = self.class(*m, class).expect("an object's class exists");
                for a in self.attrs(*m, c) {
                    if a.kind == AttrKind::Value
                        && matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                        && let Some(x) = fields.get(&a.name)
                    {
                        self.within(&self.field(*m, a, x)?, out)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Index every object that has an id; every object within `root`,
    /// which the refusals then look through.
    fn index(&mut self, root: &V<'a>) -> Result<Vec<V<'a>>, String> {
        let mut all = Vec::new();
        self.within(root, &mut all)?;
        for o in &all {
            let &V::Obj(m, class, fields) = o else {
                continue;
            };
            let Some(Value::String(id)) = fields.get("id") else {
                continue;
            };
            let mut c = self.class(m, class);
            while let Some(x) = c {
                self.ids
                    .entry((m, x.name.as_str()))
                    .or_default()
                    .entry(id.clone())
                    .or_insert(o.clone());
                c = self.superclass(m, x);
            }
        }
        Ok(all)
    }

    /// An attribute of an object, or a derived attribute of its class.
    fn nav(&self, name: &str, obj: &V<'a>) -> Result<V<'a>, String> {
        match obj {
            V::List(items) => {
                let mut out = Vec::new();
                for i in items {
                    match self.nav(name, i)? {
                        V::List(xs) => out.extend(xs),
                        V::Null => {}
                        x => out.push(x),
                    }
                }
                Ok(V::List(out))
            }
            V::Obj(m, class, fields) => {
                let c = self.class(*m, class).expect("an object's class exists");
                if let Some(a) = self.attrs(*m, c).iter().copied().find(|a| a.name == name) {
                    return self.field(*m, a, fields.get(&a.name).unwrap_or(&NULL));
                }
                let object = (*m, *class, std::ptr::from_ref(*fields));
                if let Some(v) = self.derived.get(object, name) {
                    return Ok(v);
                }
                let d: Option<&'a Derived> = self.t.derived.iter().find(|d| {
                    d.name == name
                        && self
                            .source_class_in(&d.class, d.model.as_deref())
                            .is_ok_and(|(k, dc)| k == *m && self.is_a(*m, class, dc))
                });
                match d {
                    Some(d) => {
                        let depth = self.depth.get();
                        if depth >= DEPTH {
                            return Err(format!(
                                "\"the {} of\" a {} is computed from itself more than {DEPTH} deep: a cycle?",
                                words(name),
                                d.class
                            ));
                        }
                        self.depth.set(depth + 1);
                        self.deepest.set(self.deepest.get().max(depth + 1));
                        let scope = vec![(variable(&d.class), obj.clone())];
                        let v = self.eval(&d.value, &scope);
                        self.depth.set(depth);
                        // `are` gives a list: one value is a list of one,
                        // nothing an empty list.
                        let v = match (v?, d.many) {
                            (V::List(xs), _) => V::List(xs),
                            (V::Null, true) => V::List(Vec::new()),
                            (x, true) => V::List(vec![x]),
                            (x, false) => x,
                        };
                        self.derived.keep(object, &d.name, &v);
                        Ok(v)
                    }
                    None => Err(format!("a {class} has no \"{}\"", words(name))),
                }
            }
            V::Made(class, fields) => {
                let target = self.models.len() - 1;
                let c = self
                    .class(target, class)
                    .expect("a made object's class exists");
                let a = self
                    .attrs(target, c)
                    .iter()
                    .find(|a| a.name == name)
                    .copied()
                    .ok_or_else(|| format!("a {class} has no \"{}\"", words(name)))?;
                Ok(self.made_field(target, a, fields.get(&a.name).unwrap_or(&NULL)))
            }
            // How many characters a text has: what a decision of width reads.
            V::Text(t) if name == "length" => Ok(V::Int(t.chars().count() as i64)),
            other => Err(format!(
                "\"the {} of\" needs an object, found {}",
                words(name),
                shape(other)
            )),
        }
    }

    /// `v`, just made, once it is counted among what the run holds.
    fn held(&self, v: V<'a>) -> Result<V<'a>, String> {
        let size = match &v {
            V::Text(t) => t.len(),
            V::List(items) => items.len() * size_of::<V<'_>>(),
            _ => 0,
        };
        let made = self.made.get().saturating_add(size);
        self.made.set(made);
        match made > MOST {
            true => Err(format!(
                "the texts and lists it joins take more than {} MB",
                MOST >> 20
            )),
            false => Ok(v),
        }
    }

    fn eval(&self, t: &Term, scope: &Scope<'a>) -> Result<V<'a>, String> {
        qed_model::clock::look();
        Ok(match t {
            Term::Var { name } => scope
                .iter()
                .rev()
                .chain(self.globals.iter())
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| format!("\"the {}\" is not in scope", words(name)))?,
            Term::Nav {
                name,
                object,
                distinct,
            } => {
                let v = self.nav(name, &self.eval(object, scope)?)?;
                match (v, distinct) {
                    (V::List(items), true) => {
                        let mut out: Vec<V<'a>> = Vec::new();
                        for i in items {
                            if !out.contains(&i) {
                                out.push(i);
                            }
                        }
                        V::List(out)
                    }
                    (v, _) => v,
                }
            }
            Term::First { list } => match self.eval(list, scope)? {
                // Never nothing: OCL's `first()` of an empty sequence is
                // invalid, and qed has no invalid value.
                V::List(items) => items
                    .into_iter()
                    .next()
                    .ok_or("\"the first of\" an empty list")?,
                // `the first of the range`: an object's attribute `first`.
                obj @ (V::Obj(..) | V::Made(..)) => self.nav("first", &obj)?,
                other => {
                    return Err(format!(
                        "\"the first of\" needs a list, found {}",
                        shape(&other)
                    ));
                }
            },
            // The elements before the first equal to the item.
            Term::Before { list, item } => {
                let item = self.eval(item, scope)?;
                match self.eval(list, scope)? {
                    V::List(items) => {
                        let Some(k) = items.iter().position(|i| *i == item) else {
                            return Err(format!(
                                "\"the part of … before\" a value that is not in the list, {}",
                                shape(&item)
                            ));
                        };
                        V::List(items.into_iter().take(k).collect())
                    }
                    other => {
                        return Err(format!(
                            "\"the part of … before\" needs a list, found {}",
                            shape(&other)
                        ));
                    }
                }
            }
            Term::Lookup { class, ids, each } => {
                let (k, c) = self.source_class(class)?;
                let table = self.ids.get(&(k, c));
                let find = |id: &V<'a>| -> Result<V<'a>, String> {
                    match id {
                        V::Text(id) => table
                            .and_then(|t| t.get(id))
                            .cloned()
                            .ok_or_else(|| format!("no {class} has the id \"{id}\"")),
                        V::Null => Ok(V::Null),
                        other => Err(format!("an id is a text, found {}", shape(other))),
                    }
                };
                match (self.eval(ids, scope)?, each) {
                    (V::List(items), true) => {
                        V::List(items.iter().map(find).collect::<Result<_, _>>()?)
                    }
                    (v, false) => find(&v)?,
                    (other, true) => {
                        return Err(format!(
                            "\"each {class} identified by\" needs a list of ids, found {}",
                            shape(&other)
                        ));
                    }
                }
            }
            Term::Each {
                variable,
                class,
                list,
                condition,
                key,
            } => {
                let items = match (class, self.eval(list, scope)?) {
                    (Some(c), v) => {
                        self.source_class(c)?;
                        self.inside(&v, c)?
                    }
                    (None, V::List(items)) => items,
                    (None, _) => {
                        return Err(format!("\"each {} of\" needs a list", words(variable)));
                    }
                };
                let mut out = Vec::new();
                for i in items {
                    let keep = match condition {
                        Some(c) => {
                            let mut inner = scope.clone();
                            inner.push((variable.clone(), i.clone()));
                            self.truth(c, &inner)?
                        }
                        None => true,
                    };
                    if keep {
                        out.push(i);
                    }
                }
                if let Some(key) = key {
                    let mut keyed = Vec::new();
                    for i in out {
                        let mut inner = scope.clone();
                        inner.push((variable.clone(), i.clone()));
                        keyed.push((self.eval(key, &inner)?, i));
                    }
                    let mut bad = None;
                    // Stable: equal keys keep the list's order.
                    keyed.sort_by(|(a, _), (b, _)| match (a, b) {
                        (V::Text(a), V::Text(b)) => a.cmp(b),
                        (V::Int(a), V::Int(b)) => a.cmp(b),
                        (a, _) => {
                            bad.get_or_insert(shape(a));
                            std::cmp::Ordering::Equal
                        }
                    });
                    if let Some(b) = bad {
                        return Err(format!(
                            "\"sorted by\" needs texts or numbers to compare, found {b}"
                        ));
                    }
                    out = keyed.into_iter().map(|(_, i)| i).collect();
                }
                V::List(out)
            }
            Term::Make {
                made,
                label,
                sources,
            } => {
                let args: Vec<V<'a>> = sources
                    .iter()
                    .map(|s| self.eval(s, scope))
                    .collect::<Result<_, _>>()?;
                match &args[0] {
                    V::Null => V::Null,
                    V::List(items) => {
                        let mut out = Vec::new();
                        for i in items {
                            let mut a = args.clone();
                            a[0] = i.clone();
                            out.push(self.make(self.mapping(made, label.as_deref(), &a)?, &a)?);
                        }
                        V::List(out)
                    }
                    _ => self.make(self.mapping(made, label.as_deref(), &args)?, &args)?,
                }
            }
            Term::Instance {
                made,
                fields,
                values,
            } => {
                let target = self.models.len() - 1;
                let class = self.class(target, made).expect("checked");
                let mut out = Map::new();
                for (a, (f, v)) in self
                    .attrs(target, class)
                    .iter()
                    .copied()
                    .zip(fields.iter().zip(values))
                {
                    let v = self.eval(v, scope)?;
                    let json = self
                        .output(target, a, v)
                        .map_err(|e| format!("{made} with {}: {e}", words(f)))?;
                    out.insert(a.name.clone(), json);
                }
                V::Made(class.name.as_str(), Value::Object(out))
            }
            Term::Nothing => V::Null,
            Term::Join { parts } => {
                let mut vs: Vec<V<'a>> = parts
                    .iter()
                    .map(|p| self.eval(p, scope))
                    .collect::<Result<_, _>>()?;
                // Among lists, a text joined in parentheses is one element:
                // `(the type name followed by " found_values") followed by
                // (the count type followed by " *found_count")`.
                if vs.iter().any(|v| matches!(v, V::List(_))) {
                    for (p, v) in parts.iter().zip(vs.iter_mut()) {
                        if matches!(p, Term::Join { .. }) && matches!(v, V::Text(_)) {
                            *v = V::List(vec![std::mem::replace(v, V::Null)]);
                        }
                    }
                }
                self.held(join(vs)?)?
            }
            Term::Decimal { count, decimals } => {
                text::decimal(self.eval(count, scope)?, self.eval(decimals, scope)?)?
            }
            Term::Named { naming, text } => self.named(naming, self.eval(text, scope)?)?,
            Term::Cases {
                values,
                conditions,
                other,
            } => {
                for (v, c) in values.iter().zip(conditions) {
                    if self.truth(c, scope)? {
                        return self.eval(v, scope);
                    }
                }
                self.eval(other, scope)?
            }
            Term::IntTerm { value } => V::Int(*value),
            Term::Opposite { part } => match self.eval(part, scope)? {
                V::Int(n) => V::Int(-n),
                other => {
                    return Err(format!(
                        "\"negative\" needs an integer, found {}",
                        shape(&other)
                    ));
                }
            },
            Term::Difference { left, right } => {
                match (self.eval(left, scope)?, self.eval(right, scope)?) {
                    (V::Int(a), V::Int(b)) => V::Int(
                        a.checked_sub(b)
                            .ok_or_else(|| format!("{a} minus {b} is outside the integers"))?,
                    ),
                    (a, b) => {
                        return Err(format!(
                            "\"minus\" needs two integers, found {} and {}",
                            shape(&a),
                            shape(&b)
                        ));
                    }
                }
            }
            Term::TextTerm { value } => V::Text(value.clone()),
            Term::Numbers { low, high } => {
                let bound = |t: &Term| match self.eval(t, scope)? {
                    V::Int(n) => Ok(n),
                    other => Err(qed_model::transformed::not_a_bound(shape(&other))),
                };
                let numbers = qed_model::transformed::numbers(bound(low)?, bound(high)?)?;
                self.held(V::List(numbers.map(V::Int).collect()))?
            }
            Term::Concatenation { list } => match self.eval(list, scope)? {
                V::List(items) => {
                    let mut out = String::new();
                    for i in items {
                        match i {
                            V::Text(t) => out.push_str(&t),
                            V::Int(n) => out.push_str(&n.to_string()),
                            V::Null => {}
                            other => {
                                return Err(format!(
                                    "\"the concatenation of\" joins texts, found {}",
                                    shape(&other)
                                ));
                            }
                        }
                    }
                    V::Text(out)
                }
                V::Null => V::Text(String::new()),
                V::Text(t) => V::Text(t),
                other => {
                    return Err(format!(
                        "\"the concatenation of\" needs a list of texts, found {}",
                        shape(&other)
                    ));
                }
            },
            Term::Indented { text, by } => match self.eval(text, scope)? {
                V::Text(t) => {
                    let pad = " ".repeat(usize::try_from(*by).unwrap_or(0));
                    let lines: Vec<String> = t
                        .lines()
                        .map(|l| format!("{pad}{}", l.trim_end()))
                        .collect();
                    V::Text(lines.join("\n"))
                }
                V::Null => V::Null,
                other => {
                    return Err(format!(
                        "\"indented by\" needs a text, found {}",
                        shape(&other)
                    ));
                }
            },
            Term::TextsTerm { values } => {
                V::List(values.iter().map(|v| V::Text(v.clone())).collect())
            }
            Term::TruthTerm { value } => V::Bool(*value),
            Term::All { .. }
            | Term::Any { .. }
            | Term::Negation { .. }
            | Term::Has { .. }
            | Term::Compare { .. }
            | Term::IsA { .. }
            | Term::Exists { .. } => V::Bool(self.truth(t, scope)?),
            Term::Last { list } => match self.eval(list, scope)? {
                V::List(mut items) => items.pop().ok_or("\"the last of\" an empty list")?,
                // `the last of the item`: an object's attribute `last`.
                obj @ (V::Obj(..) | V::Made(..)) => self.nav("last", &obj)?,
                other => {
                    return Err(format!(
                        "\"the last of\" needs a list, found {}",
                        shape(&other)
                    ));
                }
            },
            Term::Count { list } => match self.eval(list, scope)? {
                V::List(items) => V::Int(items.len() as i64),
                V::Null => V::Int(0),
                other => {
                    return Err(format!(
                        "\"the number of\" needs a list, found {}",
                        shape(&other)
                    ));
                }
            },
            Term::ForEach {
                variable,
                list,
                second_variable,
                second_list,
                condition,
                body,
            } => {
                let items_of = |l: &Term| -> Result<Vec<V<'a>>, String> {
                    Ok(match self.eval(l, scope)? {
                        V::List(items) => items,
                        V::Null => Vec::new(),
                        one => vec![one],
                    })
                };
                let items = items_of(list)?;
                // A second list walked side by side, as far as the shorter.
                let seconds = match (second_variable, second_list) {
                    (Some(v), Some(l)) => Some((v, items_of(l)?)),
                    _ => None,
                };
                let mut out = Vec::new();
                for (k, i) in items.into_iter().enumerate() {
                    let mut inner = scope.clone();
                    inner.push((variable.clone(), i));
                    if let Some((v, xs)) = &seconds {
                        let Some(x) = xs.get(k) else { break };
                        inner.push(((*v).clone(), x.clone()));
                    }
                    if let Some(c) = condition
                        && !self.truth(c, &inner)?
                    {
                        continue;
                    }
                    match self.eval(body, &inner)? {
                        V::List(xs) => out.extend(xs),
                        V::Null => {}
                        x => out.push(x),
                    }
                }
                V::List(out)
            }
        })
    }

    fn truth(&self, t: &Term, scope: &Scope<'a>) -> Result<bool, String> {
        Ok(match t {
            Term::All { parts } => {
                for p in parts {
                    if !self.truth(p, scope)? {
                        return Ok(false);
                    }
                }
                true
            }
            Term::Any { parts } => {
                for p in parts {
                    if self.truth(p, scope)? {
                        return Ok(true);
                    }
                }
                false
            }
            Term::Negation { part } => !self.truth(part, scope)?,
            Term::IsA { object, class } => {
                let target = self.models.len() - 1;
                match self.eval(object, scope)? {
                    V::Obj(m, c, _) => self.is_a(m, c, class),
                    V::Made(c, _) => self.is_a(target, c, class),
                    _ => false,
                }
            }
            Term::Has {
                object,
                name,
                present,
            } => {
                let v = self.nav(name, &self.eval(object, scope)?)?;
                let has = match v {
                    V::Null => false,
                    V::List(items) => !items.is_empty(),
                    _ => true,
                };
                has == *present
            }
            Term::Compare { lhs, relation, rhs } => {
                let (l, r) = (self.eval(lhs, scope)?, self.eval(rhs, scope)?);
                match relation {
                    Relation::Equal => l == r,
                    Relation::NotEqual => l != r,
                    _ => {
                        let (V::Int(a), V::Int(b)) = (&l, &r) else {
                            return Err(format!(
                                "only numbers are ordered: found {} and {}",
                                shape(&l),
                                shape(&r)
                            ));
                        };
                        match relation {
                            Relation::Less => a < b,
                            Relation::Greater => a > b,
                            Relation::AtLeast => a >= b,
                            _ => a <= b,
                        }
                    }
                }
            }
            Term::Exists {
                variable,
                class,
                list,
                condition,
            } => {
                let v = self.eval(list, scope)?;
                let candidates = match class {
                    Some(c) => {
                        self.source_class(c)?;
                        self.inside(&v, c)?
                    }
                    None => match v {
                        V::List(items) => items,
                        other => {
                            return Err(format!(
                                "\"there is a {} of\" needs a list, found {}",
                                words(variable),
                                shape(&other)
                            ));
                        }
                    },
                };
                for c in candidates {
                    let mut inner = scope.clone();
                    inner.push((variable.clone(), c));
                    if self.truth(condition, &inner)? {
                        return Ok(true);
                    }
                }
                false
            }
            other => match self.eval(other, scope)? {
                V::Bool(b) => b,
                v => return Err(format!("expected a condition, found {}", shape(&v))),
            },
        })
    }
}
