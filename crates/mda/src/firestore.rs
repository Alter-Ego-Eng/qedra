//! The settings of the `python-firestore` cartridge (`[firestore]` in a
//! profile): what the model cannot say yet about a Firestore store, kept
//! out of the model because it is a platform decision or because the
//! language has no words for it (keys, immutability, roles).

use std::collections::BTreeMap;

use serde::Deserialize;

/// How a model's classes are stored in Cloud Firestore (`[firestore]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firestore {
    /// The generated Python package; none: `<model>_firestore`.
    pub package: Option<String>,
    /// The database used when the context names none; none: `(default)`.
    pub database: Option<String>,
    /// A function `module:function` called on every repository call with
    /// the request (class and action): it gives the database to use (a
    /// named database per team, say), or a `Tenant` with the database and
    /// the caller's roles. None: the default database, no roles checked.
    /// The shape of `[mcp] context`.
    pub context: Option<String>,
    /// Whether clients may read Firestore directly, under rules generated
    /// from the roles (`read`), or never (`none`, the default: every access
    /// through a server with a service account). Clients never write.
    #[serde(default)]
    pub clients: FirestoreClients,
    /// The custom claim of a client's token that lists its roles; `roles`
    /// by default.
    pub claim: Option<String>,
    /// How an update proves it saw the latest document, for every class
    /// that does not say otherwise.
    #[serde(default)]
    pub concurrency: Concurrency,
    /// The widest line of the generated Python, as `ruff format
    /// --line-length` takes it; none: 88, ruff's default.
    pub line_length: Option<usize>,
    /// Per class, by its name in the model (`[firestore.classes.Exposure]`).
    #[serde(default)]
    pub classes: BTreeMap<String, FirestoreClass>,
    /// The roles and the classes each may read and write.
    #[serde(default)]
    pub roles: BTreeMap<String, FirestoreRole>,
}

/// Who reads Firestore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FirestoreClients {
    /// Rules deny every client; a server reads and writes.
    #[default]
    None,
    /// Clients read the classes their roles may read; writes still go
    /// through a server.
    Read,
}

/// Optimistic concurrency on updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Concurrency {
    /// The update gives the update time it read; it fails if the document
    /// changed since.
    #[default]
    UpdateTime,
    /// The document holds a version number (`_version`), raised by every
    /// update; the update gives the version it read.
    Version,
    /// Last writer wins.
    None,
}

/// The settings of one class (`[firestore.classes.NAME]`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirestoreClass {
    /// The attribute whose value is the document's id (a natural key), or
    /// `generated` for ids Firestore makes. None: the class's one
    /// `identifier` attribute.
    pub key: Option<String>,
    /// A regular expression (Python's `re.fullmatch`) every key matches,
    /// such as `[0-9a-f]{64}` for a SHA-256 in hexadecimal.
    pub key_pattern: Option<String>,
    /// The collection's id; none: the class's name in snake case, plural.
    pub collection: Option<String>,
    /// Documents are created once and never updated: a second create of
    /// the same key fails. The language cannot say it yet.
    #[serde(default)]
    pub immutable: bool,
    /// This class's concurrency, when it differs from `[firestore]`'s.
    pub concurrency: Option<Concurrency>,
}

/// A role (`[firestore.roles.NAME]`): the classes it may read and write.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirestoreRole {
    #[serde(default)]
    pub read: Vec<String>,
    /// Writing (create, update, delete) through the server; a role that
    /// writes a class also reads it.
    #[serde(default)]
    pub write: Vec<String>,
}

impl Firestore {
    /// The section as the metamodel of profiles has it.
    pub fn to_model(&self) -> qed_model::profile::FirestoreSettings {
        use qed_model::profile as m;
        let check = |c: Concurrency| match c {
            Concurrency::UpdateTime => m::ConcurrencyCheck::UpdateTime,
            Concurrency::Version => m::ConcurrencyCheck::Version,
            Concurrency::None => m::ConcurrencyCheck::NoCheck,
        };
        m::FirestoreSettings {
            package: self.package.clone(),
            database: self.database.clone(),
            context: self.context.as_deref().and_then(|c| c.split_once(':')).map(
                |(module, function)| m::ContextSettings {
                    module: module.into(),
                    function: function.into(),
                },
            ),
            clients: match self.clients {
                FirestoreClients::None => m::ClientAccess::ServerOnly,
                FirestoreClients::Read => m::ClientAccess::ClientsRead,
            },
            claim: self.claim.clone(),
            concurrency: check(self.concurrency),
            line_length: self.line_length.map(|w| w as i64),
            classes: self
                .classes
                .iter()
                .map(|(name, c)| m::StoredClassSettings {
                    name: name.clone(),
                    key: c.key.clone(),
                    key_pattern: c.key_pattern.clone(),
                    collection: c.collection.clone(),
                    immutable: c.immutable,
                    concurrency: c.concurrency.map(check),
                })
                .collect(),
            roles: self
                .roles
                .iter()
                .map(|(name, r)| m::RoleSettings {
                    name: name.clone(),
                    read: r.read.clone(),
                    write: r.write.clone(),
                })
                .collect(),
        }
    }
}
