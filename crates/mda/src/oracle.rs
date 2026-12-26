//! The lowering passes. See the crate documentation for the order, and
//! `docs/guide/lowering.md` for every rule in plain words.

use std::collections::BTreeMap;
use std::fmt;

use qed_model::ir::{
    AttrKind, Attribute, Class, Model, Multiplicity, PrimType, Sensitivity, StateMachine, TypeRef,
};
use qed_model::psm::{
    Api, AuthKind, Column, Component, ComponentKind, Database, DatabaseEngine, DeployTarget,
    Deployment, Exporter, ForeignKey, HashedSecret, HttpMethod, LogFormat, NetworkPolicy,
    Observability, Operation, OperationKind, Platform, Scaling, Secret, SecretSource, Security,
    Setting, SqlType, Table,
};

use crate::profile::{self, Profile};
use qed_model::naming::{plural, snake};

/// The model or the profile asks for something the platform cannot provide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerError {
    /// The model element (or `profile <name>`) at fault.
    pub element: String,
    pub message: String,
}

impl fmt::Display for LowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.element, self.message)
    }
}

impl std::error::Error for LowerError {}

type Result<T> = std::result::Result<T, LowerError>;

fn fail<T>(element: &str, message: impl Into<String>) -> Result<T> {
    Err(LowerError {
        element: element.to_string(),
        message: message.into(),
    })
}

/// The profile sections lowering needs, all present.
struct Settings<'p> {
    name: &'p str,
    deployment: &'p profile::Deployment,
    database: &'p profile::Database,
    security: &'p profile::Security,
    observability: &'p profile::Observability,
    scaling: &'p profile::Scaling,
}

impl<'p> Settings<'p> {
    fn of(p: &'p Profile) -> Result<Self> {
        let element = format!("profile {}", p.name);
        let need = |present: bool, section: &str| -> Result<()> {
            if present {
                Ok(())
            } else {
                fail(
                    &element,
                    format!(
                        "the profile has no [{section}] section, so it cannot lower a domain model"
                    ),
                )
            }
        };
        need(p.deployment.is_some(), "deployment")?;
        need(p.database.is_some(), "database")?;
        need(p.security.is_some(), "security")?;
        need(p.observability.is_some(), "observability")?;
        need(p.scaling.is_some(), "scaling")?;
        let s = Settings {
            name: &p.name,
            deployment: p.deployment.as_ref().unwrap(),
            database: p.database.as_ref().unwrap(),
            security: p.security.as_ref().unwrap(),
            observability: p.observability.as_ref().unwrap(),
            scaling: p.scaling.as_ref().unwrap(),
        };
        let sc = s.scaling;
        if sc.min_replicas < 1 || sc.min_replicas > sc.max_replicas {
            return fail(
                &element,
                format!(
                    "replicas must satisfy 1 <= min_replicas <= max_replicas (got {} and {})",
                    sc.min_replicas, sc.max_replicas
                ),
            );
        }
        if let Some(cpu) = sc.target_cpu_percent
            && !(1..=100).contains(&cpu)
        {
            return fail(
                &element,
                format!("target_cpu_percent must be 1 to 100 (got {cpu})"),
            );
        }
        if sc.target_cpu_percent.is_some() && sc.cpu_millicores.is_none() {
            return fail(
                &element,
                "target_cpu_percent is relative to the reserved CPU: set cpu_millicores too",
            );
        }
        for (key, v) in [
            ("cpu_millicores", sc.cpu_millicores),
            ("memory_mebibytes", sc.memory_mebibytes),
        ] {
            if v.is_some_and(|v| v < 1) {
                return fail(&element, format!("{key} must be positive"));
            }
        }
        if !(1..=65535).contains(&s.deployment.service_port) {
            return fail(&element, "service_port must be 1 to 65535");
        }
        Ok(s)
    }
}

/// Lower a domain model for a profile. The model is assumed to pass the gate.
pub fn lower(model: &Model, profile: &Profile) -> Result<Platform> {
    let settings = Settings::of(profile)?;
    let ctx = Ctx::new(model);
    let database = storage(&ctx)?;
    let mut api = api(&ctx)?;
    let security = security(&settings, &mut api);
    let service = snake(&model.name).replace('_', "-");
    let observability = observability(&settings, &mut api, &service);
    let scaling = Scaling {
        min_replicas: settings.scaling.min_replicas,
        max_replicas: settings.scaling.max_replicas,
        target_cpu_percent: settings.scaling.target_cpu_percent,
    };
    let deployment = deployment(&settings, model, &service, &security, &observability);
    Ok(Platform {
        name: service,
        profile: settings.name.to_string(),
        model_version: model.version,
        comment: model.description.clone(),
        database,
        api,
        security,
        observability,
        scaling,
        deployment,
    })
}

// ---- model index ------------------------------------------------------------

struct Ctx<'m> {
    model: &'m Model,
    by_name: BTreeMap<&'m str, &'m Class>,
}

impl<'m> Ctx<'m> {
    fn new(model: &'m Model) -> Self {
        Ctx {
            model,
            by_name: model.classes.iter().map(|c| (c.name.as_str(), c)).collect(),
        }
    }

    /// The class and its ancestors, root first.
    fn chain(&self, c: &'m Class) -> Vec<&'m Class> {
        let mut out = vec![c];
        let mut cur = c.superclass.as_deref();
        while let Some(s) = cur {
            let Some(sc) = self.by_name.get(s) else { break };
            if out.iter().any(|o| o.name == sc.name) {
                break;
            }
            out.push(sc);
            cur = sc.superclass.as_deref();
        }
        out.reverse();
        out
    }

    fn concrete(&self) -> impl Iterator<Item = &'m Class> {
        self.model
            .classes
            .iter()
            .filter(|c| !c.r#abstract && !self.embedded(c))
    }

    /// Whether objects of the class are contained once in others (`-
    /// settings: Settings`), it or a class it is a kind of: stored as JSON
    /// in their owners' rows, with no table of their own.
    fn embedded(&self, c: &Class) -> bool {
        let Some(c) = self.by_name.get(c.name.as_str()).copied() else {
            return false;
        };
        let chain = self.chain(c);
        self.model.classes.iter().flat_map(|o| &o.attrs).any(|a| {
            matches!(&a.r#type, TypeRef::ClassTypeRef { target } if a.kind == AttrKind::Value
                && single(&a.multiplicity)
                && chain.iter().any(|k| &k.name == target))
        })
    }

    /// The table of a class, which must be concrete.
    fn table_of(&self, class: &str, element: &str) -> Result<String> {
        match self.by_name.get(class) {
            Some(c) if self.embedded(c) => fail(
                element,
                format!(
                    "{class} is contained once in another object, stored in its row as JSON, so it has no table to refer to or to list"
                ),
            ),
            Some(c) if !c.r#abstract => Ok(snake(&c.name)),
            Some(_) => fail(
                element,
                format!(
                    "{class} is abstract, so it has no table to refer to; refer to one of its concrete kinds"
                ),
            ),
            None => fail(element, format!("unknown class {class}")),
        }
    }

    fn machines(&self, c: &'m Class) -> Vec<&'m StateMachine> {
        self.chain(c)
            .into_iter()
            .filter_map(|k| k.statemachine.as_ref())
            .collect()
    }
}

fn single(m: &Multiplicity) -> bool {
    m.upper == Some(1)
}

// ---- 1. storage -------------------------------------------------------------

fn sql_type(p: &PrimType) -> SqlType {
    match p {
        PrimType::Bool => SqlType::Boolean,
        PrimType::Int => SqlType::BigInt,
        PrimType::Decimal => SqlType::Numeric,
        PrimType::Moment => SqlType::Timestamp,
        PrimType::Date => SqlType::Date,
        PrimType::String | PrimType::Id => SqlType::Text,
    }
}

fn column(table: &str, name: &str, r#type: SqlType) -> Column {
    Column {
        id: format!("{table}.{name}"),
        name: name.to_string(),
        r#type,
        nullable: false,
        primary_key: false,
        allowed: Vec::new(),
        initial_value: None,
        source: None,
        comment: None,
        max_elements: None,
        max_length: None,
    }
}

fn add_column(t: &mut Table, c: Column) -> Result<()> {
    if let Some(old) = t.columns.iter().find(|o| o.name == c.name) {
        let what = |c: &Column| c.source.clone().unwrap_or_else(|| "the primary key".into());
        return fail(
            c.source.as_deref().unwrap_or(&t.source),
            format!(
                "column {} of table {} would store both {} and {}; rename one of them",
                c.name,
                t.name,
                what(old),
                what(&c)
            ),
        );
    }
    t.columns.push(c);
    Ok(())
}

/// A foreign key column `name` in `t`, referencing `target`.
fn add_reference(
    t: &mut Table,
    name: &str,
    target: &str,
    nullable: bool,
    cascade: bool,
    source: &str,
    comment: Option<String>,
) -> Result<()> {
    let mut c = column(&t.name, name, SqlType::Uuid);
    c.nullable = nullable;
    c.source = Some(source.to_string());
    c.comment = comment;
    add_column(t, c)?;
    t.foreign_keys.push(ForeignKey {
        id: format!("{}.{name}", t.name),
        column: name.to_string(),
        target: target.to_string(),
        cascade,
    });
    Ok(())
}

fn join_table(name: &str, source: &str, comment: Option<String>) -> Table {
    Table {
        id: name.to_string(),
        name: name.to_string(),
        source: source.to_string(),
        columns: Vec::new(),
        foreign_keys: Vec::new(),
        comment,
        owner_columns: Vec::new(),
    }
}

/// One side of a join table: a key column referencing `target`.
fn join_side(
    t: &mut Table,
    name: &str,
    target: &str,
    source: &str,
    comment: Option<String>,
) -> Result<()> {
    add_reference(t, name, target, false, true, source, comment)?;
    t.columns.last_mut().expect("just added").primary_key = true;
    Ok(())
}

fn storage(ctx: &Ctx<'_>) -> Result<Database> {
    // What a JSON document holds: values and objects contained once.
    for c in ctx.model.classes.iter().filter(|c| ctx.embedded(c)) {
        for a in &c.attrs {
            if is_secret(a) {
                return fail(
                    &a.id,
                    "a secret inside an object contained once is not stored yet: give it to the object that contains it",
                );
            }
            if matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                && (a.kind == AttrKind::Ref || !single(&a.multiplicity))
            {
                return fail(
                    &a.id,
                    "a reference or a list of objects inside an object contained once is not stored yet: its JSON document holds values and objects contained once",
                );
            }
        }
    }
    let mut tables: Vec<Table> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    // Phase 1: one table per concrete class, with its own columns.
    for c in ctx.concrete() {
        let name = snake(&c.name);
        let mut t = Table {
            id: name.clone(),
            name: name.clone(),
            source: c.id.clone(),
            columns: Vec::new(),
            foreign_keys: Vec::new(),
            comment: c.description.clone(),
            owner_columns: Vec::new(),
        };
        let mut key = column(&name, "id", SqlType::Uuid);
        key.primary_key = true;
        t.columns.push(key);
        for k in ctx.chain(c) {
            for a in k.attrs.iter().filter(|a| !is_secret(a)) {
                let col = snake(&a.name);
                match (&a.r#type, single(&a.multiplicity)) {
                    (TypeRef::PrimTypeRef { prim }, true) => {
                        let mut x = column(&name, &col, sql_type(prim));
                        x.nullable = a.multiplicity.lower == 0;
                        x.max_length = a.length;
                        x.source = Some(a.id.clone());
                        x.comment = a.description.clone();
                        add_column(&mut t, x)?;
                    }
                    (TypeRef::EnumTypeRef { target }, true) => {
                        let e = ctx.model.enums.iter().find(|e| &e.name == target);
                        let mut x = column(&name, &col, SqlType::Text);
                        x.nullable = a.multiplicity.lower == 0;
                        x.allowed = e
                            .map(|e| e.literals.iter().map(|l| l.name.clone()).collect())
                            .unwrap_or_default();
                        x.source = Some(a.id.clone());
                        x.comment = a.description.clone();
                        add_column(&mut t, x)?;
                    }
                    (TypeRef::ClassTypeRef { .. }, true) if a.kind == AttrKind::Value => {
                        // A contained object: a JSON document in the row.
                        let mut x = column(&name, &col, SqlType::Jsonb);
                        x.nullable = a.multiplicity.lower == 0;
                        x.source = Some(a.id.clone());
                        x.comment = a.description.clone();
                        add_column(&mut t, x)?;
                    }
                    (TypeRef::ClassTypeRef { target }, true) => {
                        let target = ctx.table_of(target, &a.id)?;
                        add_reference(
                            &mut t,
                            &format!("{col}_id"),
                            &target,
                            a.multiplicity.lower == 0,
                            a.kind == AttrKind::Value,
                            &a.id,
                            a.description.clone(),
                        )?;
                    }
                    (TypeRef::PrimTypeRef { .. } | TypeRef::EnumTypeRef { .. }, false) => {
                        // A list with a maximum: an array column, empty at first.
                        let Some(max) = a.multiplicity.upper else {
                            return fail(
                                &a.id,
                                "a list of values needs a maximum to be stored: write `list of at most N ...`",
                            );
                        };
                        let mut x = match &a.r#type {
                            TypeRef::PrimTypeRef { prim } => column(&name, &col, sql_type(prim)),
                            TypeRef::EnumTypeRef { target } => {
                                let mut x = column(&name, &col, SqlType::Text);
                                x.allowed = ctx
                                    .model
                                    .enums
                                    .iter()
                                    .find(|e| &e.name == target || &e.id == target)
                                    .map(|e| e.literals.iter().map(|l| l.name.clone()).collect())
                                    .unwrap_or_default();
                                x
                            }
                            TypeRef::ClassTypeRef { .. } => unreachable!("matched above"),
                        };
                        x.max_elements = Some(max);
                        x.max_length = a.length;
                        x.initial_value = Some("{}".into());
                        x.source = Some(a.id.clone());
                        x.comment = a.description.clone();
                        add_column(&mut t, x)?;
                    }
                    (TypeRef::ClassTypeRef { .. }, false) => {} // phase 2
                }
            }
        }
        for sm in ctx.machines(c) {
            let mut x = column(&name, &snake(&sm.name), SqlType::Text);
            x.allowed = sm.states.iter().map(|s| s.name.clone()).collect();
            x.initial_value = Some(qed_model::tuml::names::last_segment(&sm.initial).to_string());
            x.source = Some(sm.id.clone());
            x.comment = sm.description.clone();
            add_column(&mut t, x)?;
        }
        index.insert(c.name.clone(), tables.len());
        tables.push(t);
    }
    // Phase 2: relationships. Lists of parts point back at their whole; lists
    // of references and many-to-many associations get join tables.
    let mut joins: Vec<Table> = Vec::new();
    for c in ctx.concrete() {
        let owner = snake(&c.name);
        for k in ctx.chain(c) {
            for a in &k.attrs {
                let TypeRef::ClassTypeRef { target } = &a.r#type else {
                    continue;
                };
                if single(&a.multiplicity) {
                    continue;
                }
                let target_table = ctx.table_of(target, &a.id)?;
                match a.kind {
                    AttrKind::Value => {
                        let t = &mut tables[index[target.as_str()]];
                        add_reference(
                            t,
                            &format!("{owner}_id"),
                            &owner,
                            true,
                            true,
                            &a.id,
                            a.description.clone(),
                        )?;
                    }
                    AttrKind::Ref => {
                        let col = snake(&a.name);
                        let mut j =
                            join_table(&format!("{owner}_{col}"), &a.id, a.description.clone());
                        let own = format!("{owner}_id");
                        let other = if target_table == owner {
                            format!("{col}_id")
                        } else {
                            format!("{target_table}_id")
                        };
                        join_side(&mut j, &own, &owner, &a.id, None)?;
                        join_side(&mut j, &other, &target_table, &a.id, None)?;
                        joins.push(j);
                    }
                }
            }
        }
    }
    for assoc in &ctx.model.associations {
        let ends = &assoc.ends;
        let tables_of: Vec<String> = ends
            .iter()
            .map(|e| ctx.table_of(&e.participant, &e.id))
            .collect::<Result<_>>()?;
        match ends.as_slice() {
            [a, b] if single(&a.multiplicity) || single(&b.multiplicity) => {
                // The key goes on the side that refers to exactly one row: the
                // table of the other end. One-to-one: on the second end.
                let (one, one_table, many) = if single(&a.multiplicity) {
                    (a, &tables_of[0], b)
                } else {
                    (b, &tables_of[1], a)
                };
                let t = &mut tables[index[many.participant.as_str()]];
                add_reference(
                    t,
                    &format!("{}_id", snake(&one.name)),
                    one_table,
                    one.multiplicity.lower == 0,
                    false,
                    &one.id,
                    one.description
                        .clone()
                        .or_else(|| assoc.description.clone()),
                )?;
            }
            _ => {
                let mut j = join_table(&snake(&assoc.name), &assoc.id, assoc.description.clone());
                for (e, target) in ends.iter().zip(&tables_of) {
                    join_side(
                        &mut j,
                        &format!("{}_id", snake(&e.name)),
                        target,
                        &e.id,
                        e.description.clone(),
                    )?;
                }
                joins.push(j);
            }
        }
    }
    // A class whose objects belong to one of two owners (`A Load belongs to
    // a Floor or a Wall.`): the keys of its owners, exactly one set.
    for c in ctx.concrete() {
        let mut columns = Vec::new();
        for o in &c.owners {
            let end = ctx
                .model
                .associations
                .iter()
                .find_map(|a| match a.ends.as_slice() {
                    [x, y] if single(&x.multiplicity) || single(&y.multiplicity) => {
                        let (one, many) = if single(&x.multiplicity) {
                            (x, y)
                        } else {
                            (y, x)
                        };
                        (many.participant == c.name && &one.participant == o).then_some(one)
                    }
                    _ => None,
                });
            let Some(end) = end else {
                return fail(
                    &c.id,
                    format!("{} belongs to {o}, but no association relates them", c.name),
                );
            };
            columns.push(format!("{}_id", snake(&end.name)));
        }
        tables[index[c.name.as_str()]].owner_columns = columns;
    }
    for j in joins {
        if tables.iter().any(|t| t.name == j.name) {
            return fail(
                &j.source,
                format!(
                    "its join table {} has the name of another table; rename one of them",
                    j.name
                ),
            );
        }
        tables.push(j);
    }
    let secrets = secrets(ctx, &tables)?;
    Ok(Database {
        engine: DatabaseEngine::Postgres,
        tables,
        secrets,
    })
}

fn is_secret(a: &Attribute) -> bool {
    a.sensitivity == Some(Sensitivity::Secret)
}

/// A table for each secret of each class, its ancestors' first.
fn secrets(ctx: &Ctx<'_>, tables: &[Table]) -> Result<Vec<HashedSecret>> {
    let mut out = Vec::new();
    for c in ctx.concrete() {
        let owner = snake(&c.name);
        for a in ctx.chain(c).iter().flat_map(|k| &k.attrs) {
            if !is_secret(a) {
                continue;
            }
            let column = snake(&a.name);
            let name = format!("{owner}_{column}_secret");
            if tables.iter().any(|t| t.name == name) {
                return fail(
                    &a.id,
                    format!("its table {name} has the name of another table; rename one of them"),
                );
            }
            out.push(HashedSecret {
                id: format!("{owner}.{column}.secret"),
                name,
                source: a.id.clone(),
                owner: owner.clone(),
                required: a.multiplicity.lower > 0,
                min_length: a.minimum_length,
                max_length: a.length,
                guesses: 5,
                wait_minutes: 15,
            });
        }
    }
    Ok(out)
}

// ---- 2. API -----------------------------------------------------------------

fn operation(id: String, kind: OperationKind, method: HttpMethod, path: String) -> Operation {
    Operation {
        id,
        kind,
        method,
        path,
        resource: None,
        source: None,
        event: None,
        authenticated: false,
        span: String::new(),
    }
}

fn api(ctx: &Ctx<'_>) -> Result<Api> {
    let base = "/api".to_string();
    let mut ops = vec![operation(
        "health".into(),
        OperationKind::Health,
        HttpMethod::Get,
        "/health".into(),
    )];
    for c in ctx.concrete() {
        let table = snake(&c.name);
        let collection = format!("{base}/{}", plural(&table).replace('_', "-"));
        let item = format!("{collection}/{{id}}");
        let machines = ctx.machines(c);
        let mut crud = vec![
            (
                "list",
                OperationKind::List,
                HttpMethod::Get,
                collection.clone(),
            ),
            (
                "create",
                OperationKind::Create,
                HttpMethod::Post,
                collection.clone(),
            ),
            ("read", OperationKind::Read, HttpMethod::Get, item.clone()),
            (
                "update",
                OperationKind::Update,
                HttpMethod::Patch,
                item.clone(),
            ),
        ];
        // Objects with a life cycle are never deleted: they reach a final state.
        if machines.is_empty() {
            crud.push((
                "delete",
                OperationKind::Delete,
                HttpMethod::Delete,
                item.clone(),
            ));
        }
        for (name, kind, method, path) in crud {
            let mut op = operation(format!("{table}.{name}"), kind, method, path);
            op.resource = Some(table.clone());
            op.source = Some(c.id.clone());
            ops.push(op);
        }
        for sm in machines {
            let mut seen: Vec<&str> = Vec::new();
            for t in &sm.transitions {
                let event = t.event.name.as_str();
                if seen.contains(&event) {
                    continue;
                }
                seen.push(event);
                let e = snake(event);
                let mut op = operation(
                    format!("{table}.event.{e}"),
                    OperationKind::Event,
                    HttpMethod::Post,
                    format!("{item}/{}", e.replace('_', "-")),
                );
                op.resource = Some(table.clone());
                op.source = Some(sm.id.clone());
                op.event = Some(event.to_string());
                ops.push(op);
            }
        }
        // A guess at a secret, in the body of a request.
        for a in ctx.chain(c).iter().flat_map(|k| &k.attrs) {
            if !is_secret(a) {
                continue;
            }
            let name = snake(&a.name);
            let mut op = operation(
                format!("{table}.check.{name}"),
                OperationKind::Check,
                HttpMethod::Post,
                format!("{item}/{}/check", name.replace('_', "-")),
            );
            op.resource = Some(table.clone());
            op.source = Some(a.id.clone());
            ops.push(op);
        }
        // Queries: a finder answers on the collection, a query of a list or
        // one that follows an association on one object. All read, so all
        // are GET, but for one asked with personal data: the address of a
        // request is kept by servers and proxies, its body is not.
        for q in &ctx.model.queries {
            let at = if q.follows.is_some() {
                if q.context.as_deref() == Some(c.id.as_str()) {
                    &item
                } else {
                    continue;
                }
            } else if q.selects.as_deref() == Some(c.id.as_str()) {
                &collection
            } else if q.context.as_deref() == Some(c.id.as_str()) {
                &item
            } else {
                continue;
            };
            let name = snake(&q.name);
            let marked = q.params.iter().any(|p| p.sensitivity.is_some());
            let mut op = operation(
                format!("{table}.query.{name}"),
                OperationKind::Query,
                if marked {
                    HttpMethod::Post
                } else {
                    HttpMethod::Get
                },
                format!("{at}/queries/{}", name.replace('_', "-")),
            );
            op.resource = Some(table.clone());
            op.source = Some(q.id.clone());
            ops.push(op);
        }
    }
    for q in &ctx.model.queries {
        let class = q.selects.as_ref().or(q.context.as_ref());
        if !ops.iter().any(|o| o.source.as_ref() == Some(&q.id)) {
            return fail(
                &q.id,
                format!(
                    "{} is not stored in a table of its own (an abstract class, or one contained once in another): query a class with a table",
                    class.map_or("its class", |c| c.as_str())
                ),
            );
        }
    }
    let mut paths: BTreeMap<(String, String), &str> = BTreeMap::new();
    for op in &ops {
        let key = (method_name(&op.method).to_string(), op.path.clone());
        if let Some(other) = paths.insert(key, &op.id) {
            return fail(
                op.source.as_deref().unwrap_or(&op.id),
                format!(
                    "operations {other} and {} would share {} {}; rename one of them",
                    op.id,
                    method_name(&op.method),
                    op.path
                ),
            );
        }
    }
    Ok(Api {
        base_path: base,
        operations: ops,
    })
}

pub(crate) fn method_name(m: &HttpMethod) -> &'static str {
    match m {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Patch => "PATCH",
        HttpMethod::Delete => "DELETE",
    }
}

// ---- 3. security ------------------------------------------------------------

fn security(s: &Settings<'_>, api: &mut Api) -> Security {
    // Secure by default: every operation but the health check needs a caller
    // identity. The Lean gate checks this property of the PSM independently.
    for op in &mut api.operations {
        op.authenticated = op.kind != OperationKind::Health;
    }
    let source = match s.security.secrets {
        profile::Secrets::Generated => SecretSource::Generated,
        profile::Secrets::External => SecretSource::External,
    };
    let secret = |name: &str, purpose: &str| Secret {
        name: name.to_string(),
        source: source.clone(),
        purpose: purpose.to_string(),
    };
    let mut secrets = vec![secret(
        "database-url",
        "connection string of the database, with its credentials",
    )];
    if !s.database.managed {
        secrets.push(secret(
            "database-password",
            "password of the database owner",
        ));
    }
    if s.security.auth == profile::Auth::StaticToken {
        secrets.push(secret("api-token", "bearer token that clients send"));
    }
    let mut security = Security {
        auth: match s.security.auth {
            profile::Auth::StaticToken => AuthKind::StaticToken,
            profile::Auth::Oidc => AuthKind::Oidc,
        },
        tls: s.security.tls,
        network_policy: match s.security.network_policy {
            profile::NetworkPolicy::Open => NetworkPolicy::Open,
            profile::NetworkPolicy::DefaultDeny => NetworkPolicy::DefaultDeny,
        },
        secrets,
    };
    // In the order of their names: a query of the PSM metamodel (step 27).
    security.secrets = security.secrets_by_name().into_iter().cloned().collect();
    security
}

// ---- 4. observability -------------------------------------------------------

fn exporter(e: profile::Exporter) -> Exporter {
    match e {
        profile::Exporter::Otlp => Exporter::Otlp,
        profile::Exporter::Off => Exporter::Off,
    }
}

fn observability(s: &Settings<'_>, api: &mut Api, service: &str) -> Observability {
    // Span names follow the OpenTelemetry HTTP convention: "METHOD route".
    for op in &mut api.operations {
        op.span = format!("{} {}", method_name(&op.method), op.path);
    }
    Observability {
        service_name: service.to_string(),
        logs: match s.observability.logs {
            profile::Logs::JsonStdout => LogFormat::JsonStdout,
        },
        traces: exporter(s.observability.traces),
        metrics: exporter(s.observability.metrics),
    }
}

// ---- 5. deployment ----------------------------------------------------------

fn value(name: &str, v: &str) -> Setting {
    Setting {
        name: name.to_string(),
        value: Some(v.to_string()),
        secret: None,
    }
}

fn secret_ref(name: &str, secret: &str) -> Setting {
    Setting {
        name: name.to_string(),
        value: None,
        secret: Some(secret.to_string()),
    }
}

fn operator(name: &str) -> Setting {
    Setting {
        name: name.to_string(),
        value: None,
        secret: None,
    }
}

fn deployment(
    s: &Settings<'_>,
    model: &Model,
    service: &str,
    security: &Security,
    observability: &Observability,
) -> Deployment {
    let collector = s.observability.collector_image.as_ref();
    let port = s.deployment.service_port;
    let mut settings = vec![
        secret_ref("DATABASE_URL", "database-url"),
        value("LOG_FORMAT", "json"),
        value("PORT", &port.to_string()),
    ];
    match security.auth {
        AuthKind::StaticToken => settings.push(secret_ref("API_TOKEN", "api-token")),
        AuthKind::Oidc => {
            settings.push(operator("OIDC_ISSUER"));
            settings.push(operator("OIDC_AUDIENCE"));
        }
    }
    if observability.traces == Exporter::Otlp || observability.metrics == Exporter::Otlp {
        settings.push(match collector {
            Some(_) => value("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
            None => operator("OTEL_EXPORTER_OTLP_ENDPOINT"),
        });
        // OTLP over HTTP: the one transport every OpenTelemetry SDK ships.
        settings.push(value("OTEL_EXPORTER_OTLP_PROTOCOL", "http/protobuf"));
        settings.push(value("OTEL_SERVICE_NAME", service));
    }
    let mut service_component = Component {
        name: service.to_string(),
        kind: ComponentKind::Service,
        image: format!("{service}:{}", model.version),
        port: Some(port),
        replicas: s.scaling.min_replicas,
        cpu_millicores: s.scaling.cpu_millicores,
        memory_mebibytes: s.scaling.memory_mebibytes,
        settings,
    };
    // In the order of their names: a query of the PSM metamodel (step 27).
    service_component.settings = service_component
        .settings_by_name()
        .into_iter()
        .cloned()
        .collect();
    let mut components = vec![service_component];
    if !s.database.managed {
        components.push(Component {
            name: "database".into(),
            kind: ComponentKind::Database,
            image: s.database.image.clone(),
            port: Some(5432),
            replicas: 1,
            cpu_millicores: None,
            memory_mebibytes: None,
            settings: vec![
                value("POSTGRES_DB", &service.replace('-', "_")),
                secret_ref("POSTGRES_PASSWORD", "database-password"),
            ],
        });
    }
    if let Some(image) = collector {
        components.push(Component {
            name: "collector".into(),
            kind: ComponentKind::Collector,
            image: image.clone(),
            port: Some(4318),
            replicas: 1,
            cpu_millicores: None,
            memory_mebibytes: None,
            settings: Vec::new(),
        });
    }
    Deployment {
        target: match s.deployment.target {
            profile::Target::Compose => DeployTarget::Compose,
            profile::Target::Kubernetes => DeployTarget::Kubernetes,
        },
        components,
    }
}
