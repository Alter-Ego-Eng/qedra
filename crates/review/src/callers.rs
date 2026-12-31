//! What a client written for the model before still can do with a generated
//! service after a change (step 64b): each route of the API before and after,
//! and field by field what is sent and read, as the `rust-axum` cartridge has
//! them. A request is refused for an unknown field, for one that is missing,
//! and for a value outside the type; the state of an object is read and never
//! sent.

use std::collections::BTreeMap;

use qed_model::ir::{Attribute, Class, Id, Model, Parameter, Range, TypeRef};
use qed_model::naming::snake;
use qed_model::plan::{CalledRoute, Difficulty, Meeting, Standing};
use qed_model::psm::{Column, HashedSecret, Operation, OperationKind, Platform, SqlType, Table};
use qed_model::tuml::{ElementKind, names, names::words};

use crate::changes::{Comparison, Kind, name};
use crate::platform::{method, sql};
use crate::stored::narrower;

/// The platforms of the two models of a comparison, as generators read them
/// (states inside others made flat).
#[derive(Debug, Clone, Copy)]
pub struct Platforms<'a> {
    pub was: &'a Platform,
    /// Of the model before with the renames followed, in the same order: an
    /// operation of it that is there after the change is the old one, under
    /// its new name.
    pub followed: &'a Platform,
    pub will: &'a Platform,
}

/// The routes of the service, before and after.
pub fn routes(c: &Comparison<'_>, of: Platforms<'_>) -> Vec<CalledRoute> {
    let Platforms {
        was,
        followed,
        will,
    } = of;
    let old = Side {
        model: &c.followed,
        platform: followed,
    };
    let new = Side {
        model: c.new,
        platform: will,
    };
    let mut out = Vec::new();
    let mut kept = Vec::new();
    for (o, f) in was.api.operations.iter().zip(&followed.api.operations) {
        let here = |x: &&Operation| x.method == f.method && x.path == f.path;
        let mut route = CalledRoute {
            method: method(&o.method).into(),
            path: o.path.clone(),
            now: None,
            standing: Standing::Withheld,
            sending: Vec::new(),
            reading: Vec::new(),
        };
        if let Some(n) = will.api.operations.iter().find(here) {
            kept.push(&n.id);
            let names = names_before(was, o, followed, f);
            sending(&mut route.sending, c, &old, f, &new, n, &names);
            reading(&mut route.reading, &old, f, &new, n, &names);
            route.standing = match route.sending.is_empty() && route.reading.is_empty() {
                true => Standing::Served,
                false => Standing::Altered,
            };
            if n.path != o.path {
                route.standing = Standing::Readdressed;
                route.now = Some(n.path.clone());
            }
        }
        out.push(route);
    }
    for n in will
        .api
        .operations
        .iter()
        .filter(|n| !kept.contains(&&n.id))
    {
        out.push(CalledRoute {
            method: method(&n.method).into(),
            path: n.path.clone(),
            now: None,
            standing: Standing::Offered,
            sending: Vec::new(),
            reading: Vec::new(),
        });
    }
    out
}

struct Side<'a> {
    model: &'a Model,
    platform: &'a Platform,
}

/// A field of a request or an answer.
struct Field<'a> {
    name: String,
    form: String,
    /// The only values it has; none: any of its type.
    values: Vec<String>,
    /// Whether an object is created only with it.
    needed: bool,
    nullable: bool,
    sent: bool,
    read: bool,
    limits: Limits<'a>,
    /// What a contained object holds.
    holds: Option<serde_json::Value>,
}

#[derive(Default)]
struct Limits<'a> {
    range: Option<&'a Range>,
    decimals: Option<i64>,
    longest: Option<i64>,
    shortest: Option<i64>,
    most: Option<i64>,
    fewest: Option<i64>,
    format: Option<&'a Id>,
}

/// The names of the columns before the change, by those the renames leave.
fn names_before(
    was: &Platform,
    o: &Operation,
    followed: &Platform,
    f: &Operation,
) -> BTreeMap<String, String> {
    let of = |p: &Platform, op: &Operation| -> Vec<String> {
        let table = table_of(p, op);
        let columns = table
            .iter()
            .flat_map(|t| &t.columns)
            .map(|c| c.name.clone());
        let secrets = p.database.secrets.iter();
        let own = secrets.filter(|s| table.is_some_and(|t| t.name == s.owner || t.id == s.owner));
        columns.chain(own.map(secret_field)).collect()
    };
    of(followed, f).into_iter().zip(of(was, o)).collect()
}

/// What a request calls a secret: its attribute. Its own name is that of the
/// table of its hashes, which no client sees.
fn secret_field(s: &HashedSecret) -> String {
    snake(names::last_segment(&s.source))
}

fn table_of<'a>(p: &'a Platform, op: &Operation) -> Option<&'a Table> {
    let name = op.resource.as_ref()?;
    p.database.tables.iter().find(|t| t.name == *name)
}

impl<'a> Side<'a> {
    fn attribute(&self, id: Option<&Id>) -> Option<&'a Attribute> {
        let mut all = self.model.classes.iter().flat_map(|c| &c.attrs);
        all.find(|a| Some(&a.id) == id)
    }

    /// The class of an object contained in a column.
    fn contained(&self, id: Option<&Id>) -> Option<&'a Class> {
        let target = match self.attribute(id).map(|a| &a.r#type) {
            Some(TypeRef::ClassTypeRef { target }) => target,
            Some(_) => return None,
            None => {
                let mut ends = self.model.associations.iter().flat_map(|a| &a.ends);
                &ends.find(|e| Some(&e.id) == id)?.participant
            }
        };
        self.model.classes.iter().find(|c| c.id == *target)
    }

    fn column(&self, c: &Column) -> Field<'a> {
        let a = self.attribute(c.source.as_ref());
        let machines = self
            .model
            .classes
            .iter()
            .filter_map(|k| k.statemachine.as_ref());
        let state = machines
            .into_iter()
            .any(|m| Some(&m.id) == c.source.as_ref());
        let own = c.primary_key || state || a.is_some_and(|a| a.creator);
        let unit = a
            .and_then(|a| a.unit.as_ref())
            .map(|u| format!(" in {}", u.name));
        let list = if c.max_elements.is_some() {
            "list of "
        } else {
            ""
        };
        Field {
            name: c.name.clone(),
            form: format!("{list}{}{}", sql(&c.r#type), unit.unwrap_or_default()),
            values: c.allowed.clone(),
            needed: !c.nullable && a.is_none_or(|a| a.initial.is_none()),
            nullable: c.nullable,
            sent: !own,
            read: true,
            limits: Limits {
                range: a.and_then(|a| a.range.as_ref()),
                decimals: a.and_then(|a| a.decimals),
                longest: c.max_length,
                shortest: a.and_then(|a| a.minimum_length),
                most: c.max_elements,
                fewest: a.map(|a| a.multiplicity.lower),
                format: a.and_then(|a| a.format.as_ref()),
            },
            holds: (c.r#type == SqlType::Jsonb)
                .then(|| self.contained(c.source.as_ref()))
                .flatten()
                .map(|k| self.form_of(k, 0)),
        }
    }

    /// What a contained object is made of, without its words.
    fn form_of(&self, k: &Class, depth: usize) -> serde_json::Value {
        let one = |a: &Attribute| {
            let mut plain = a.clone();
            plain.description = None;
            plain.synonyms.clear();
            plain.initial = None;
            let inner = match &a.r#type {
                TypeRef::ClassTypeRef { target } if depth < 8 => {
                    let mut all = self.model.classes.iter();
                    all.find(|c| c.id == *target)
                        .map(|c| self.form_of(c, depth + 1))
                }
                _ => None,
            };
            serde_json::json!([plain, inner])
        };
        k.attrs.iter().map(one).collect()
    }

    /// The fields of the objects of an operation's table.
    fn fields(&self, op: &Operation) -> Vec<Field<'a>> {
        let Some(t) = table_of(self.platform, op) else {
            return Vec::new();
        };
        let mut out: Vec<Field<'a>> = t.columns.iter().map(|c| self.column(c)).collect();
        // A secret is sent, and never read.
        for s in &self.platform.database.secrets {
            if s.owner == t.name || s.owner == t.id {
                out.push(Field {
                    name: secret_field(s),
                    form: "text".into(),
                    values: Vec::new(),
                    needed: s.required,
                    nullable: !s.required,
                    sent: true,
                    read: false,
                    limits: Limits {
                        longest: s.max_length,
                        shortest: s.min_length,
                        ..Limits::default()
                    },
                    holds: None,
                });
            }
        }
        out
    }

    fn parameter(&self, p: &'a Parameter) -> Field<'a> {
        let (form, values) = match &p.r#type {
            TypeRef::EnumTypeRef { target } => {
                let all = self.model.enums.iter().filter(|e| e.id == *target);
                let values = all.flat_map(|e| &e.literals).map(|l| l.name.clone());
                ("text".to_string(), values.collect())
            }
            TypeRef::ClassTypeRef { .. } => ("uuid".into(), Vec::new()),
            TypeRef::PrimTypeRef { prim } => (format!("{prim:?}").to_lowercase(), Vec::new()),
        };
        let unit = p.unit.as_ref().map(|u| format!(" in {}", u.name));
        let list = if p.capacity.is_some() { "list of " } else { "" };
        Field {
            name: snake(&p.name),
            form: format!("{list}{form}{}", unit.unwrap_or_default()),
            values,
            needed: true,
            nullable: false,
            sent: true,
            read: false,
            limits: Limits {
                range: p.range.as_ref(),
                decimals: p.decimals,
                longest: p.length,
                shortest: p.minimum_length,
                most: p.capacity,
                fewest: p.fewest,
                format: p.format.as_ref(),
            },
            holds: None,
        }
    }

    /// The parameters of an event or a query.
    fn parameters(&self, op: &Operation) -> Vec<Field<'a>> {
        let params: Option<&'a Vec<Parameter>> = match op.kind {
            OperationKind::Event => {
                let machines = self
                    .model
                    .classes
                    .iter()
                    .filter_map(|c| c.statemachine.as_ref());
                let own = machines.filter(|m| Some(&m.id) == op.source.as_ref());
                let mut events = own.flat_map(|m| &m.transitions).map(|t| &t.event);
                events
                    .find(|e| Some(&e.name) == op.event.as_ref())
                    .map(|e| &e.params)
            }
            OperationKind::Query => {
                let mut all = self.model.queries.iter();
                all.find(|q| Some(&q.id) == op.source.as_ref())
                    .map(|q| &q.params)
            }
            _ => None,
        };
        params
            .into_iter()
            .flatten()
            .map(|p| self.parameter(p))
            .collect()
    }

    /// When an event does something: from where, on what condition.
    fn conditions(&self, op: &Operation) -> serde_json::Value {
        match op.kind {
            OperationKind::Event => {
                let machines = self
                    .model
                    .classes
                    .iter()
                    .filter_map(|c| c.statemachine.as_ref());
                let own = machines.filter(|m| Some(&m.id) == op.source.as_ref());
                let all = own.flat_map(|m| &m.transitions);
                all.filter(|t| Some(&t.event.name) == op.event.as_ref())
                    .map(|t| serde_json::json!([t.source, t.guard]))
                    .collect()
            }
            OperationKind::Query => {
                let mut all = self.model.queries.iter();
                all.find(|q| Some(&q.id) == op.source.as_ref())
                    .map(|q| serde_json::json!([q.condition, q.ordering, q.distinct, q.projection]))
                    .unwrap_or_default()
            }
            _ => serde_json::Value::Null,
        }
    }
}

fn meet(difficulty: Difficulty, about: &str) -> Meeting {
    Meeting {
        difficulty,
        about: about.to_string(),
        old: None,
        new: None,
    }
}

fn becomes(difficulty: Difficulty, about: &str, old: String, new: String) -> Meeting {
    Meeting {
        old: Some(old),
        new: Some(new),
        ..meet(difficulty, about)
    }
}

fn sending(
    out: &mut Vec<Meeting>,
    c: &Comparison<'_>,
    old: &Side<'_>,
    o: &Operation,
    new: &Side<'_>,
    n: &Operation,
    names: &BTreeMap<String, String>,
) {
    use OperationKind as K;
    let body = matches!(o.kind, K::Create | K::Update);
    let (a, b) = match body {
        true => (old.fields(o), new.fields(n)),
        false => (old.parameters(o), new.parameters(n)),
    };
    let called = |f: &Field<'_>| match body {
        true => names.get(&f.name).unwrap_or(&f.name).clone(),
        false => f.name.clone(),
    };
    let a: Vec<&Field<'_>> = a.iter().filter(|f| f.sent).collect();
    let b: Vec<&Field<'_>> = b.iter().filter(|f| f.sent).collect();
    for f in &a {
        let known = called(f);
        // A client sends the name it knows.
        let Some(g) = b.iter().find(|g| g.name == known) else {
            out.push(meet(Difficulty::FieldGone, &known));
            continue;
        };
        if f.form != g.form || f.holds != g.holds {
            out.push(becomes(
                Difficulty::TypeOther,
                &known,
                f.form.clone(),
                g.form.clone(),
            ));
            continue;
        }
        for v in f
            .values
            .iter()
            .filter(|v| !g.values.contains(v) && !g.values.is_empty())
        {
            out.push(meet(Difficulty::ValueRefused, &format!("{known}: {v}")));
        }
        if let Some((x, y)) = f.limits.lower(&g.limits) {
            out.push(becomes(Difficulty::LimitsNarrower, &known, x, y));
        }
        // It could be left out when an object is created, or cleared.
        if g.needed && !f.needed && o.kind == K::Create
            || f.nullable && !g.nullable && o.kind == K::Update
        {
            out.push(meet(Difficulty::FieldNeeded, &known));
        }
    }
    for g in b.iter().filter(|g| g.needed && o.kind != K::Update) {
        if !a.iter().any(|f| called(f) == g.name) {
            out.push(meet(Difficulty::FieldNeeded, &g.name));
        }
    }
    if matches!(o.kind, K::Create | K::Update | K::Event) {
        let mut rules = c.items.iter().filter(|i| {
            let e = i.element();
            let kinds = matches!(i.kind, Kind::Added | Kind::Changed);
            e.kind == ElementKind::Rule && kinds && Some(snake(&e.owner)) == n.resource
        });
        for i in &mut rules {
            out.push(meet(
                Difficulty::RuleOther,
                name(i.element()).trim_matches('"'),
            ));
        }
    }
    if o.kind == K::Event && old.conditions(o) != new.conditions(n) {
        let event = words(o.event.as_deref().unwrap_or_default());
        out.push(meet(Difficulty::ConditionOther, &event));
    }
}

fn reading(
    out: &mut Vec<Meeting>,
    old: &Side<'_>,
    o: &Operation,
    new: &Side<'_>,
    n: &Operation,
    names: &BTreeMap<String, String>,
) {
    use OperationKind as K;
    if o.kind == K::Query && old.conditions(o) != new.conditions(n) {
        let query = o.source.as_deref().unwrap_or_default();
        out.push(meet(
            Difficulty::ConditionOther,
            &words(names::last_segment(query)),
        ));
    }
    // A query answers with objects of its table, or with one value of them.
    let of = |s: &Side<'_>, op: &Operation| {
        let mut all = s.model.queries.iter();
        let q = all.find(|q| Some(&q.id) == op.source.as_ref());
        q.is_some_and(|q| q.selects.is_some() && q.projection.is_none())
    };
    let whole = match o.kind {
        K::List | K::Create | K::Read | K::Update | K::Event => true,
        K::Query => of(old, o) && of(new, n),
        _ => false,
    };
    if !whole {
        return;
    }
    let (a, b) = (old.fields(o), new.fields(n));
    for f in a.iter().filter(|f| f.read) {
        let known = names.get(&f.name).unwrap_or(&f.name);
        let Some(g) = b.iter().find(|g| g.read && g.name == *known) else {
            out.push(meet(Difficulty::FieldGone, known));
            continue;
        };
        if f.form != g.form || f.holds != g.holds {
            out.push(becomes(
                Difficulty::TypeOther,
                known,
                f.form.clone(),
                g.form.clone(),
            ));
            continue;
        }
        for v in g
            .values
            .iter()
            .filter(|v| !f.values.contains(v) && !f.values.is_empty())
        {
            out.push(meet(Difficulty::ValueUnheard, &format!("{known}: {v}")));
        }
        if g.nullable && !f.nullable {
            out.push(meet(Difficulty::MayBeNull, known));
        }
    }
}

impl Limits<'_> {
    /// What was and is allowed, when a value that was accepted may not be.
    fn lower(&self, new: &Limits<'_>) -> Option<(String, String)> {
        let any = || "any".to_string();
        let said = |r: Option<&Range>, d| r.map_or_else(any, |r: &Range| r.text(d));
        if narrower(self.range, new.range) {
            return Some((
                said(self.range, self.decimals),
                said(new.range, new.decimals),
            ));
        }
        let most = |x: Option<i64>, y: Option<i64>, what: &str| {
            let less = y.is_some_and(|y| x.is_none_or(|x| y < x));
            let of = |v: Option<i64>| v.map_or_else(any, |v| format!("at most {v} {what}"));
            less.then(|| (of(x), of(y)))
        };
        let least = |x: Option<i64>, y: Option<i64>, what: &str| {
            let more = y.unwrap_or(0) > x.unwrap_or(0);
            let of = |v: Option<i64>| format!("at least {} {what}", v.unwrap_or(0));
            more.then(|| (of(x), of(y)))
        };
        most(self.longest, new.longest, "characters")
            .or_else(|| least(self.shortest, new.shortest, "characters"))
            .or_else(|| most(self.most, new.most, "values"))
            // For one value, whether it must be there is told as such.
            .or_else(|| match new.most {
                Some(_) => least(self.fewest, new.fewest, "values"),
                None => None,
            })
            .or_else(|| {
                let of = |f: Option<&Id>| f.map_or_else(any, |f| f.clone());
                (new.format.is_some() && self.format != new.format)
                    .then(|| (of(self.format), of(new.format)))
            })
    }
}

#[cfg(test)]
mod tests;
