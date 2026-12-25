//! The `python-firestore` cartridge: Python repositories that store a
//! model's classes in Google Cloud Firestore, on the official
//! `google-cloud-firestore` client.
//!
//! - Each class is a collection of documents; a class composed in another
//!   (`- revisions: list of Revision`) is its subcollection
//!   (`projects/{project}/revisions/{revision}`).
//! - An object contained once (`- settings: Settings`) is a map field of
//!   the document; one of several kinds is a map naming its kind
//!   ([`embedded`]).
//! - A document's id is the model's identifier: the profile names the
//!   attribute (a natural key, a text such as `H-01` or a SHA-256, with a
//!   pattern), or the class's one `identifier` attribute is; `generated`
//!   lets Firestore make ids.
//! - An association with one end to one object is a field holding the path
//!   of that object, checked to exist when written.
//! - Queries of the model become repository methods and the composite
//!   indexes they need (`firestore.indexes.json`); a value a query reads
//!   from another document is copied into the queried one and kept in step
//!   by every write ([`queries`]).
//! - Every write is checked against the model's types and bounds before the
//!   call, runs in a transaction, and fails without writing when refused:
//!   immutable classes are create-only, updates carry an optimistic
//!   concurrency token (update time or version), a document is not deleted
//!   while it has parts or another refers to it.
//! - The database of each call comes from a context function the profile
//!   names (a named database per team), and `firestore.rules` from roles.
//!
//! What the model does not say is in the profile (`[firestore]`,
//! `qed_mda::firestore`).

mod embedded;
mod fanout;
mod python;
mod queries;
mod rights;
mod rules;
mod store;

use qed_cartridge_api::python_layout as layout;
use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_api::bounded::unsupported;
use qed_cartridge_api::targets;
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_mda::firestore::{Concurrency, Firestore, FirestoreClients};
use qed_model::ir::{AttrKind, Attribute, Class, Expr, Model, Parameter, PrimType, Range, TypeRef};

pub struct PythonFirestore;

/// The client versions with `FieldFilter` and named databases.
const FIRESTORE_SDK: &str = ">=2.16,<3";

/// The most documents one write may change besides its own: a transaction
/// holds at most 500 writes.
pub(crate) const MAX_COPIES: usize = 499;

impl Cartridge for PythonFirestore {
    fn id(&self) -> &'static str {
        "python-firestore"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["firestore"]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        let Some(settings) = input.settings.and_then(|p| p.firestore.as_ref()) else {
            return Err(unsupported(
                &model.name,
                "the Firestore store needs a `[firestore]` section in the profile",
            ));
        };
        let width = settings.line_length.unwrap_or(layout::WIDTH);
        // The fixed parts are written in lines of at most 88 columns.
        if !(layout::WIDTH..=320).contains(&width) {
            return Err(unsupported(
                &model.name,
                format!(
                    "the line length {width} is not from 88 (the fixed parts' lines) to 320 (ruff's limit)"
                ),
            ));
        }
        layout::with_width(width, || self.files(model, settings, out))
    }
}

impl PythonFirestore {
    fn files(
        &self,
        model: &Model,
        settings: &Firestore,
        out: &mut Emitter,
    ) -> Result<(), CartridgeError> {
        let schema = Schema::new(model, settings)?;
        let p = schema.package.clone();
        out.emit("pyproject.toml", python::pyproject(&schema))?;
        out.emit(".gitignore", "__pycache__/\n*.egg-info/\n")?;
        out.emit(format!("{p}/__init__.py"), python::init(&schema))?;
        out.emit(format!("{p}/contract.py"), python::relaid(python::CONTRACT))?;
        out.emit(format!("{p}/model.py"), python::model(&schema))?;
        out.emit(format!("{p}/paths.py"), python::paths(&schema))?;
        out.emit(format!("{p}/access.py"), python::access(&schema))?;
        out.emit(
            format!("{p}/store.py"),
            python::relaid(&store::store(&schema)),
        )?;
        out.emit("firestore.rules", rules::rules(&schema))?;
        out.emit("firestore.indexes.json", queries::indexes(&schema))?;
        Ok(())
    }
}

/// Everything the files are printed from.
pub(crate) struct Schema {
    pub model: String,
    pub version: i64,
    pub package: String,
    pub database: String,
    /// The context function: module and function.
    pub context: Option<(String, String)>,
    pub clients: FirestoreClients,
    pub claim: String,
    /// In the model's order of classes.
    pub collections: Vec<Collection>,
    /// The classes contained once in others, a part after those it holds.
    pub parts: Vec<embedded::Part>,
    pub queries: Vec<queries::Query>,
    /// By name: the classes each reads and writes.
    pub roles: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)>,
    /// The model's actors and rights (step 36), checked on every call.
    pub rights: Option<rights::Rights>,
}

/// The collection of one class.
pub(crate) struct Collection {
    /// The class's name in the model and in Python (`Exposure`).
    pub class: String,
    /// The constant of its shape in `model.py` (`EXPOSURE`).
    pub shape: String,
    /// The collection's id (`exposures`).
    pub name: String,
    /// The name of its key in paths and parameters (`exposure`).
    pub var: String,
    pub description: Option<String>,
    /// The collection of the class it is composed in.
    pub parent: Option<usize>,
    /// The collections composed in it.
    pub parts: Vec<usize>,
    /// The field whose value is the document's id; none: generated ids.
    pub key: Option<usize>,
    pub immutable: bool,
    pub concurrency: Concurrency,
    pub fields: Vec<Field>,
    /// Values copied from referenced documents for queries.
    pub copies: Vec<Copy>,
    /// The reference fields to the owners of a class whose objects belong
    /// to one of two owners (`A Load belongs to a Floor or a Wall.`):
    /// exactly one is set, checked on every write; each with the owner's
    /// collection, for the repository's `of_floor`.
    pub owners: Vec<(String, usize)>,
}

/// A stored value of a document.
pub(crate) struct Field {
    /// The attribute's or end's id in the model (`Exposure.band`,
    /// `Records.instrument`).
    pub id: String,
    pub value: Value,
    /// The Python literal of its initial value.
    pub initial: Option<String>,
    /// The collection whose document it refers to, by path.
    pub reference: Option<usize>,
}

/// A value of another document, copied for a query
/// (`instrument__kind`: the kind of the instrument).
pub(crate) struct Copy {
    pub field: String,
    /// The reference field (`instrument`) and the referenced collection.
    pub reference: String,
    pub source: usize,
    /// The copied field of the referenced document (`kind`).
    pub attr: String,
}

/// What a value is, as Firestore stores it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Integer,
    Number,
    Boolean,
    Text,
    Choice,
    /// The path of another document.
    Reference,
    /// An instant in UTC: a timezone-aware `datetime`, stored as a
    /// Firestore timestamp.
    Moment,
    /// A day of the calendar: a `date`, stored as its ISO 8601 text
    /// (`2026-12-24`), whose order is the order of the days.
    Date,
    /// An object contained once: a map of its fields.
    Object,
    /// An object of one of several kinds: a map with a `kind` key.
    Union,
}

/// The contract of a field or of a query's parameter.
#[derive(Clone, Debug)]
pub(crate) struct Value {
    /// The name in Python and in the document (`seconds`).
    pub name: String,
    pub kind: Kind,
    pub optional: bool,
    /// A list: at least `fewest`, at most `capacity` values.
    pub list: bool,
    pub fewest: i64,
    pub capacity: Option<i64>,
    pub unit: Option<String>,
    /// Bounds as Python literals, in the unit; a decimal's may be
    /// excluded (`greater than 0`).
    pub minimum: Option<String>,
    pub maximum: Option<String>,
    pub minimum_excluded: bool,
    pub maximum_excluded: bool,
    pub decimals: Option<u32>,
    pub length: Option<i64>,
    /// The fewest characters of a text.
    pub min_length: Option<i64>,
    /// The name of the text format the whole text is written as; its
    /// regular expression is the `pattern`.
    pub format: Option<String>,
    pub choices: Vec<String>,
    /// The enumeration of a choice.
    pub enumeration: Option<String>,
    /// A regular expression every text matches (a format's, a key's, or a
    /// reference's path).
    pub pattern: Option<String>,
    /// The class a reference refers to, or of a contained object.
    pub target: Option<String>,
    /// The constants of the contracts a contained object may have, one
    /// per kind.
    pub parts: Vec<String>,
}

/// A name as Python writes it: snake case, escaped if it is a reserved
/// word of `model/targets/python.tuml` (`lambda_`).
pub fn py_name(name: &str) -> String {
    targets::escape(
        targets::python(),
        qed_model::naming::snake(name).trim_matches('_'),
    )
}

/// `>` lines are wrapped prose: one line.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_identifier(word: &str) -> bool {
    let mut c = word.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// A collection id qed accepts: lower-case words, never `__…__`.
fn is_collection_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether a key pattern can be written in a Python raw string and a rules
/// file without escaping.
fn is_plain_pattern(p: &str) -> bool {
    !p.is_empty() && !p.contains(['"', '\'', '\n']) && !p.ends_with('\\')
}

/// The class each class is composed in (`- revisions: list of Revision`),
/// by id: a class has one whole at most.
fn contained(model: &Model) -> Result<BTreeMap<String, String>, CartridgeError> {
    let mut parent = BTreeMap::new();
    for c in &model.classes {
        for a in &c.attrs {
            let (AttrKind::Value, TypeRef::ClassTypeRef { target }) = (&a.kind, &a.r#type) else {
                continue;
            };
            if a.multiplicity.upper == Some(1) {
                continue;
            }
            if let Some(other) = parent.insert(target.clone(), c.id.clone()) {
                return Err(unsupported(
                    &a.id,
                    format!(
                        "{target} is already composed in {other}: a document has one parent collection"
                    ),
                ));
            }
        }
    }
    Ok(parent)
}

impl Schema {
    fn new(model: &Model, s: &Firestore) -> Result<Schema, CartridgeError> {
        let refuse = |reason: String| unsupported(&model.name, reason);
        let package = match &s.package {
            Some(p) if !is_identifier(p) => {
                return Err(refuse(format!("the package `{p}` is not a Python name")));
            }
            Some(p) => p.clone(),
            None => format!("{}_firestore", py_name(&model.name).trim_end_matches('_')),
        };
        let context = match &s.context {
            None => None,
            Some(c) => match c.split_once(':') {
                Some((m, f)) if m.split('.').all(is_identifier) && is_identifier(f) => {
                    Some((m.to_string(), f.to_string()))
                }
                _ => {
                    return Err(refuse(format!(
                        "the context `{c}` is not `module:function`"
                    )));
                }
            },
        };
        let database = s.database.clone().unwrap_or_else(|| "(default)".into());
        if database != "(default)"
            && !(database.starts_with(|c: char| c.is_ascii_lowercase())
                && database
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        {
            return Err(refuse(format!(
                "the database `{database}` is not a Firestore database id"
            )));
        }
        let claim = s.claim.clone().unwrap_or_else(|| "roles".into());
        if !is_identifier(&claim) {
            return Err(refuse(format!("the claim `{claim}` is not a name")));
        }
        let known = |name: &str, what: &str| {
            if model.classes.iter().any(|c| c.name == name) {
                Ok(())
            } else {
                Err(refuse(format!(
                    "{what} names the class `{name}`, which the model does not have"
                )))
            }
        };
        for name in s.classes.keys() {
            known(name, "`[firestore.classes]`")?;
        }
        let mut roles = BTreeMap::new();
        for (role, r) in &s.roles {
            if !role.starts_with(|c: char| c.is_ascii_lowercase())
                || !role
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(refuse(format!("the role `{role}` is not a role name")));
            }
            for c in r.read.iter().chain(&r.write) {
                known(c, &format!("the role `{role}`"))?;
            }
            let write: BTreeSet<String> = r.write.iter().cloned().collect();
            let read = r
                .read
                .iter()
                .cloned()
                .chain(write.iter().cloned())
                .collect();
            roles.insert(role.clone(), (read, write));
        }
        if s.clients == FirestoreClients::Read && roles.is_empty() {
            return Err(refuse(
                "clients read under rules made from roles: add `[firestore.roles.NAME]`".into(),
            ));
        }
        let parents = contained(model)?;
        let parts = embedded::parts(model)?;
        let stored: Vec<&Class> = model
            .classes
            .iter()
            .filter(|c| !parts.iter().any(|p| p.class == c.name))
            .collect();
        for (child, parent) in &parents {
            if !stored.iter().any(|c| &c.id == child) || !stored.iter().any(|c| &c.id == parent) {
                return Err(unsupported(
                    child,
                    "the class is contained once in an object and in a list too: a map and a document are not one object",
                ));
            }
        }
        let index_of = |id: &str| stored.iter().position(|c| c.id == id);
        let mut collections = Vec::new();
        for c in &stored {
            collections.push(collection(model, c, s)?);
        }
        for (child, parent) in &parents {
            let (Some(ci), Some(pi)) = (index_of(child), index_of(parent)) else {
                continue;
            };
            collections[ci].parent = Some(pi);
            collections[pi].parts.push(ci);
        }
        for (i, c) in collections.iter().enumerate() {
            let mut seen = vec![i];
            let mut at = c.parent;
            while let Some(p) = at {
                if seen.contains(&p) {
                    return Err(unsupported(
                        &c.class,
                        "the class is composed in itself: a collection cannot be its own subcollection",
                    ));
                }
                seen.push(p);
                at = collections[p].parent;
            }
        }
        let mut names = BTreeSet::new();
        for c in &collections {
            if !names.insert(c.name.clone()) {
                return Err(unsupported(
                    &c.class,
                    format!(
                        "two classes are stored in collections named `{}`: name one in `[firestore.classes]` (`collection`)",
                        c.name
                    ),
                ));
            }
        }
        references(model, &mut collections)?;
        let mut schema = Schema {
            model: model.name.clone(),
            version: model.version,
            package,
            database,
            context,
            clients: s.clients,
            claim,
            collections,
            parts,
            queries: Vec::new(),
            roles,
            rights: None,
        };
        for q in &model.queries {
            let query = queries::query(model, &mut schema, q)?;
            let taken = schema
                .queries
                .iter()
                .any(|o| o.owner == query.owner && o.name == query.name);
            if !store::free(&query.name) || taken {
                return Err(unsupported(
                    &q.id,
                    format!(
                        "`{}` is already a method of the {} repository: rename the query",
                        query.name, schema.collections[query.owner].class
                    ),
                ));
            }
            schema.queries.push(query);
        }
        schema.rights = rights::rights(model, &schema, s)?;
        Ok(schema)
    }

    pub(crate) fn find(&self, class_id: &str) -> Option<usize> {
        self.collections.iter().position(|c| c.class == class_id)
    }

    /// The collections from the top down to `i`.
    pub(crate) fn chain(&self, i: usize) -> Vec<usize> {
        let mut chain = vec![i];
        while let Some(p) = self.collections[*chain.last().expect("not empty")].parent {
            chain.push(p);
        }
        chain.reverse();
        chain
    }

    /// The documents that refer to collection `i`: (referring collection,
    /// its reference field).
    pub(crate) fn referrers(&self, i: usize) -> Vec<(usize, &Field)> {
        let mut out = Vec::new();
        for (j, c) in self.collections.iter().enumerate() {
            for f in &c.fields {
                if f.reference == Some(i) {
                    out.push((j, f));
                }
            }
        }
        out
    }
}

/// The collection of a class, its fields from its attributes.
fn collection(model: &Model, c: &Class, s: &Firestore) -> Result<Collection, CartridgeError> {
    if c.r#abstract || c.superclass.is_some() {
        return Err(unsupported(
            &c.id,
            "inheritance is not stored yet: a class with a superclass, or an abstract one",
        ));
    }
    if c.statemachine.is_some() {
        return Err(unsupported(
            &c.id,
            "state machines are not stored yet: their events would be writes of their own",
        ));
    }
    let settings = s.classes.get(&c.name).cloned().unwrap_or_default();
    let name = match &settings.collection {
        Some(n) if !is_collection_id(n) => {
            return Err(unsupported(
                &c.id,
                format!("the collection `{n}` is not lower-case words"),
            ));
        }
        Some(n) => n.clone(),
        None => qed_model::naming::plural(&py_name(&c.name)),
    };
    let mut fields = Vec::new();
    for a in &c.attrs {
        match (&a.kind, &a.r#type) {
            (AttrKind::Value, TypeRef::ClassTypeRef { .. }) if a.multiplicity.upper != Some(1) => {
                continue;
            }
            (AttrKind::Value, TypeRef::ClassTypeRef { .. }) => fields.push(Field {
                id: a.id.clone(),
                value: embedded::value(model, a)?,
                initial: None,
                reference: None,
            }),
            (AttrKind::Ref, TypeRef::ClassTypeRef { target }) => {
                if a.multiplicity.upper != Some(1) {
                    return Err(unsupported(
                        &a.id,
                        "a list of references is not stored yet: use an association with one end to one object",
                    ));
                }
                fields.push(reference(&a.id, &a.name, target, a.multiplicity.lower == 0));
            }
            _ => fields.push(Field {
                id: a.id.clone(),
                value: attribute(model, a)?,
                initial: if a.creator {
                    // Left out, the store writes the caller.
                    Some("\"\"".to_string())
                } else {
                    initial(model, a)?
                },
                reference: None,
            }),
        }
    }
    let key = match settings.key.as_deref() {
        Some("generated") => None,
        Some(k) => Some(
            fields
                .iter()
                .position(|f| f.value.name == py_name(k) || f.id == format!("{}.{k}", c.id))
                .ok_or_else(|| {
                    unsupported(
                        &c.id,
                        format!("the key `{k}` is not an attribute of the class"),
                    )
                })?,
        ),
        None => {
            let ids: Vec<usize> = c
                .attrs
                .iter()
                .filter(|a| matches!(a.r#type, TypeRef::PrimTypeRef { prim: PrimType::Id }))
                .filter_map(|a| fields.iter().position(|f| f.id == a.id))
                .collect();
            match ids[..] {
                [one] => Some(one),
                _ => {
                    return Err(unsupported(
                        &c.id,
                        "the class has no key: give it one `identifier` attribute, or name its key in `[firestore.classes]` (`key = \"ATTRIBUTE\"`, or `\"generated\"`)",
                    ));
                }
            }
        }
    };
    if let Some(k) = key {
        let id = fields[k].id.clone();
        let v = &mut fields[k].value;
        if v.optional || v.list || !matches!(v.kind, Kind::Text | Kind::Integer) {
            return Err(unsupported(
                &id,
                "a key is one text, identifier or integer, never optional",
            ));
        }
        if let Some(p) = &settings.key_pattern {
            if v.kind != Kind::Text || !is_plain_pattern(p) {
                return Err(unsupported(
                    &id,
                    "a key pattern is a regular expression on a text key, without quotes",
                ));
            }
            // A key with a format has the format's pattern already: the
            // profile may repeat it, never contradict it.
            if let (Some(f), Some(own)) = (&v.format, &v.pattern)
                && own != p
            {
                return Err(unsupported(
                    &id,
                    format!(
                        "the key is written as {f} (`{own}`), and `key_pattern` gives another pattern: leave `key_pattern` out, the format serves as the key's pattern"
                    ),
                ));
            }
            v.pattern = Some(p.clone());
        }
    } else if settings.key_pattern.is_some() {
        return Err(unsupported(&c.id, "generated keys have no pattern"));
    }
    Ok(Collection {
        class: c.name.clone(),
        shape: py_name(&c.name).to_uppercase(),
        var: py_name(&c.name),
        name,
        description: c.description.as_deref().map(one_line),
        parent: None,
        parts: Vec::new(),
        key,
        immutable: settings.immutable,
        concurrency: settings.concurrency.unwrap_or(s.concurrency),
        fields,
        copies: Vec::new(),
        owners: Vec::new(),
    })
}

fn reference(id: &str, name: &str, target: &str, optional: bool) -> Field {
    Field {
        id: id.to_string(),
        value: Value {
            optional,
            ..Value::plain(py_name(name), Kind::Reference)
        },
        initial: None,
        reference: Some(usize::MAX),
    }
    .with_target(target)
}

impl Field {
    /// The target class is resolved to its collection in [`references`];
    /// until then it waits in the pattern.
    fn with_target(mut self, target: &str) -> Field {
        self.value.pattern = Some(target.to_string());
        self
    }
}

/// Associations with one end to one object become reference fields on the
/// other end's class; then every reference gets its collection and the
/// pattern of the paths it may hold.
fn references(model: &Model, collections: &mut [Collection]) -> Result<(), CartridgeError> {
    let at = |id: &str, cs: &[Collection]| {
        let name = model.classes.iter().find(|c| c.id == id)?;
        cs.iter().position(|c| c.class == name.name)
    };
    for a in &model.associations {
        let [one, two] = &a.ends[..] else {
            return Err(unsupported(
                &a.id,
                "an association of more than two ends is not stored",
            ));
        };
        let single = |e: &qed_model::ir::AssociationEnd| e.multiplicity.upper == Some(1);
        let (holder, held) = match (single(one), single(two)) {
            (false, true) => (one, two),
            (true, false) => (two, one),
            (true, true) => {
                return Err(unsupported(
                    &a.id,
                    "a one-to-one association is not stored yet: write it as a reference on one class",
                ));
            }
            (false, false) => {
                return Err(unsupported(
                    &a.id,
                    "a many-to-many association needs a collection of links, not stored yet",
                ));
            }
        };
        let Some(i) = at(&holder.participant, collections) else {
            continue;
        };
        // The end at an owner of the holder's class: one of its owners.
        if model
            .classes
            .iter()
            .any(|c| c.id == holder.participant && c.owners.contains(&held.participant))
            && let Some(o) = at(&held.participant, collections)
        {
            collections[i].owners.push((py_name(&held.name), o));
        }
        let f = reference(
            &held.id,
            &held.name,
            &held.participant,
            held.multiplicity.lower == 0,
        );
        if collections[i]
            .fields
            .iter()
            .any(|g| g.value.name == f.value.name)
        {
            return Err(unsupported(
                &held.id,
                format!(
                    "the end `{}` has the name of an attribute of {}",
                    held.name, holder.participant
                ),
            ));
        }
        collections[i].fields.push(f);
    }
    let mut patterns = Vec::new();
    for c in collections.iter() {
        patterns.push(path_pattern(collections, c));
    }
    for ci in 0..collections.len() {
        for fi in 0..collections[ci].fields.len() {
            if collections[ci].fields[fi].reference.is_none() {
                continue;
            }
            let target = collections[ci].fields[fi]
                .value
                .pattern
                .clone()
                .unwrap_or_default();
            let Some(t) = at(&target, collections) else {
                return Err(unsupported(
                    &collections[ci].fields[fi].id,
                    format!("{target} is not a stored class"),
                ));
            };
            let class = collections[t].class.clone();
            let f = &mut collections[ci].fields[fi];
            f.reference = Some(t);
            f.value.pattern = Some(patterns[t].clone());
            f.value.target = Some(class);
        }
    }
    Ok(())
}

/// The regular expression of the paths of a collection's documents: each
/// key as its pattern says (the format's or the profile's), so that a
/// malformed reference is refused when written, not later as missing.
pub(crate) fn path_pattern(collections: &[Collection], c: &Collection) -> String {
    let segment = |c: &Collection| {
        let key = c
            .key
            .and_then(|k| c.fields[k].value.pattern.as_deref())
            .map_or("[^/]+".to_string(), |p| format!("(?:{p})"));
        format!("{}/{key}", c.name)
    };
    let mut parts = vec![segment(c)];
    let mut at = c.parent;
    while let Some(p) = at {
        parts.push(segment(&collections[p]));
        at = collections[p].parent;
    }
    parts.reverse();
    parts.join("/")
}

impl Value {
    pub(crate) fn plain(name: String, kind: Kind) -> Value {
        Value {
            name,
            kind,
            optional: false,
            list: false,
            fewest: 0,
            capacity: None,
            unit: None,
            minimum: None,
            maximum: None,
            minimum_excluded: false,
            maximum_excluded: false,
            decimals: None,
            length: None,
            min_length: None,
            format: None,
            choices: Vec::new(),
            enumeration: None,
            pattern: None,
            target: None,
            parts: Vec::new(),
        }
    }
}

/// The contract of an attribute.
pub(crate) fn attribute(model: &Model, a: &Attribute) -> Result<Value, CartridgeError> {
    let mut v = typed(
        model,
        &a.id,
        &a.name,
        &a.r#type,
        a.range.as_ref(),
        (a.minimum_length, a.length),
        a.format.as_deref(),
        a.decimals,
        a.unit.as_ref().map(|u| u.name.as_str()),
    )?;
    match (a.multiplicity.lower, a.multiplicity.upper) {
        (1, Some(1)) => {}
        (0, Some(1)) => v.optional = true,
        (lower, upper) => {
            v.list = true;
            v.fewest = lower;
            v.capacity = upper;
        }
    }
    Ok(v)
}

/// The contract of a query's parameter.
pub(crate) fn parameter(
    model: &Model,
    owner: &str,
    p: &Parameter,
) -> Result<Value, CartridgeError> {
    let mut v = typed(
        model,
        owner,
        &p.name,
        &p.r#type,
        p.range.as_ref(),
        (p.minimum_length, p.length),
        p.format.as_deref(),
        p.decimals,
        p.unit.as_ref().map(|u| u.name.as_str()),
    )?;
    if p.capacity.is_some() {
        return Err(unsupported(
            owner,
            format!(
                "the parameter `{}`: a list is not a query's parameter here",
                p.name
            ),
        ));
    }
    v.capacity = None;
    Ok(v)
}

#[allow(clippy::too_many_arguments)]
fn typed(
    model: &Model,
    element: &str,
    name: &str,
    ty: &TypeRef,
    range: Option<&Range>,
    (min_length, length): (Option<i64>, Option<i64>),
    format: Option<&str>,
    decimals: Option<i64>,
    unit: Option<&str>,
) -> Result<Value, CartridgeError> {
    let resolution = decimals;
    let decimals = decimals.map(|d| d as u32);
    let mut v = Value::plain(py_name(name), Kind::Text);
    // Lowered models name the resolution (`metres with 2 decimals`).
    v.unit = unit.map(|u| match decimals {
        Some(d) => u
            .trim_end_matches(&format!(" with {d} decimals"))
            .to_string(),
        None => u.to_string(),
    });
    v.decimals = decimals;
    v.length = length;
    v.min_length = min_length;
    if let Some(id) = format {
        let Some(f) = qed_cartridge_api::pattern::find(model, id) else {
            return Err(unsupported(
                element,
                format!("`{name}`: its text format {id} is not in the model"),
            ));
        };
        v.format = Some(f.name.clone());
        v.pattern = Some(qed_cartridge_api::pattern::regex(&f.pattern));
        // The lengths the format fixes, when the model states none (`2
        // uppercase letters`: exactly 2 characters).
        if v.length.is_none() {
            v.length = qed_cartridge_api::pattern::longest(&f.pattern);
        }
        if v.min_length.is_none() {
            let fewest = qed_cartridge_api::pattern::shortest(&f.pattern);
            v.min_length = (fewest > 0).then_some(fewest);
        }
    }
    match ty {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Int | PrimType::Decimal => {
                v.kind = if decimals.is_some() || *prim == PrimType::Decimal {
                    Kind::Number
                } else {
                    Kind::Integer
                };
                if let Some(r) = range {
                    // A decimal's range may have one bound only.
                    v.minimum = r.has_min().then(|| r.number(r.min, resolution));
                    v.maximum = r.has_max().then(|| r.number(r.max, resolution));
                    v.minimum_excluded = r.min_excluded;
                    v.maximum_excluded = r.max_excluded;
                }
            }
            PrimType::Bool => v.kind = Kind::Boolean,
            PrimType::String | PrimType::Id => v.kind = Kind::Text,
            PrimType::Moment => v.kind = Kind::Moment,
            PrimType::Date => v.kind = Kind::Date,
        },
        TypeRef::EnumTypeRef { target } => {
            let Some(e) = model.enums.iter().find(|e| &e.id == target) else {
                return Err(unsupported(
                    element,
                    format!("{target} is not in the model"),
                ));
            };
            v.kind = Kind::Choice;
            v.choices = e.literals.iter().map(|l| l.name.clone()).collect();
            v.enumeration = Some(e.name.clone());
        }
        TypeRef::ClassTypeRef { target } => {
            return Err(unsupported(
                element,
                format!("`{name}`: an object of {target} is not a value here"),
            ));
        }
    }
    Ok(v)
}

/// The Python literal of an attribute's initial value.
pub(crate) fn initial(model: &Model, a: &Attribute) -> Result<Option<String>, CartridgeError> {
    let Some(e) = &a.initial else {
        return Ok(None);
    };
    let decimals = a.decimals.map(|d| d as u32);
    literal(model, e, decimals)
        .map(Some)
        .ok_or_else(|| unsupported(&a.id, "its initial value is not a literal"))
}

/// The Python literal of a literal of the model.
pub(crate) fn literal(model: &Model, e: &Expr, decimals: Option<u32>) -> Option<String> {
    Some(match e {
        Expr::BoolLit { value } => if *value { "True" } else { "False" }.into(),
        Expr::IntLit { value } => match decimals {
            Some(d) => qed_model::decimals::text(*value, d),
            None => value.to_string(),
        },
        Expr::DecimalLit { value } => value.to_string(),
        Expr::StringLit { value } => python::lit(value),
        Expr::EnumLit { literal } => python::lit(
            &model
                .enums
                .iter()
                .flat_map(|e| &e.literals)
                .find(|l| &l.id == literal)?
                .name,
        ),
        Expr::Unary {
            op: qed_model::ir::UnaryOp::Neg,
            operand,
        } => format!("-{}", literal(model, operand, decimals)?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_patterns() {
        assert_eq!(py_name("pinnedNotes"), "pinned_notes");
        assert_eq!(py_name("lambda"), "lambda_");
        assert!(is_collection_id("exposures") && !is_collection_id("Exposures"));
        assert!(is_plain_pattern("[0-9a-f]{64}") && !is_plain_pattern("a'b"));
    }
}
