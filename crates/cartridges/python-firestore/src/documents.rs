//! The store as an instance of `model/self/document-store.tuml`, which
//! `model/transformations/python-firestore.tuml` writes in Python.

use qed_mda::firestore::{Concurrency, FirestoreClients};
use qed_model::contracts::{ContractValue, ValueKind};
use qed_model::documentstore as d;

use crate::queries::{Beside, Filter, Operand, Query, Scope};
use crate::rights::{ClassRight, Holder, Rights};
use crate::{Collection, Field, Kind, Schema, Value};

/// Everything the files are written from.
pub(crate) fn store(s: &Schema) -> d::DocumentStore {
    d::DocumentStore {
        model: s.model.clone(),
        version: s.version,
        package: s.package.clone(),
        database: s.database.clone(),
        context: s
            .context
            .as_ref()
            .map(|(module, function)| d::StoreContext {
                module: module.clone(),
                function: function.clone(),
            }),
        readable: s.clients == FirestoreClients::Read,
        claim: s.claim.clone(),
        collections: s.collections.iter().map(|c| collection(s, c)).collect(),
        parts: s
            .parts
            .iter()
            .map(|p| {
                let general = p.superclass.as_deref();
                let above = |x: &&crate::embedded::Part| {
                    general.is_some_and(|g| x.class == g || x.shape == g)
                };
                d::StoredPart {
                    name: p.class.clone(),
                    constant: p.shape.clone(),
                    description: p.description.as_deref().map(crate::one_line),
                    general: s.parts.iter().find(above).map(|x| x.class.clone()),
                    r#abstract: p.r#abstract,
                    own: p.own.iter().map(|f| field(s, f)).collect(),
                    fields: p.fields.iter().map(|f| field(s, f)).collect(),
                }
            })
            .collect(),
        queries: s.queries.iter().map(|q| query(s, q)).collect(),
        roles: s
            .roles
            .iter()
            .map(|(name, (reads, writes))| d::StoreRole {
                name: name.clone(),
                reads: reads.iter().cloned().collect(),
                writes: writes.iter().cloned().collect(),
            })
            .collect(),
        rights: s.rights.as_ref().map(rights),
        copy_limit: crate::MAX_COPIES as i64,
    }
}

fn collection(s: &Schema, c: &Collection) -> d::Collection {
    let class = |i: usize| s.collections[i].class.clone();
    d::Collection {
        id: c.class.clone(),
        constant: c.shape.clone(),
        collection: c.name.clone(),
        title: c.name.replace('_', " "),
        variable: c.var.clone(),
        description: c.description.clone(),
        parent: c.parent.map(class),
        parts: c.parts.iter().map(|p| class(*p)).collect(),
        key: c.key.map(|k| c.fields[k].value.name.clone()),
        immutable: c.immutable,
        concurrency: match c.concurrency {
            Concurrency::UpdateTime => d::Concurrency::UpdateTime,
            Concurrency::Version => d::Concurrency::Version,
            Concurrency::None => d::Concurrency::LastWrite,
        },
        fields: c.fields.iter().map(|f| field(s, f)).collect(),
        copies: c
            .copies
            .iter()
            .map(|x| d::CopiedValue {
                field: x.field.clone(),
                reference: x.reference.clone(),
                source: class(x.source),
                copied: x.attr.clone(),
            })
            .collect(),
        owners: c
            .owners
            .iter()
            .map(|(f, o)| d::OwnerReference {
                field: f.clone(),
                owner: class(*o),
            })
            .collect(),
    }
}

fn field(s: &Schema, f: &Field) -> d::StoredField {
    d::StoredField {
        contract: contract(s, &f.id, &f.value, f.marked),
        initial: f.initial.clone(),
        refers: f.reference.map(|r| s.collections[r].class.clone()),
    }
}

fn contract(s: &Schema, element: &str, v: &Value, marked: bool) -> ContractValue {
    // A part is named by its constant until here.
    let kinds = v.parts.iter().filter_map(|shape| {
        let part = s.parts.iter().find(|p| &p.shape == shape)?;
        Some(part.class.clone())
    });
    ContractValue {
        element: element.to_string(),
        role: format!("`{}`", v.name),
        title: v.name.replace('_', " "),
        name: v.name.clone(),
        keyword: v.name.clone(),
        kind: match v.kind {
            Kind::Integer => ValueKind::Integer,
            Kind::Number => ValueKind::Number,
            Kind::Boolean => ValueKind::Boolean,
            Kind::Text => ValueKind::Text,
            Kind::Choice => ValueKind::Choice,
            Kind::Reference => ValueKind::Reference,
            Kind::Moment => ValueKind::Moment,
            Kind::Date => ValueKind::Date,
            Kind::Object => ValueKind::Object,
            Kind::Union => ValueKind::Union,
        },
        unit: v.unit.clone(),
        minimum: v.minimum.clone(),
        maximum: v.maximum.clone(),
        minimum_excluded: v.minimum_excluded,
        maximum_excluded: v.maximum_excluded,
        decimals: v.decimals.map(i64::from),
        minimum_length: v.min_length,
        length: v.length,
        format: v.format.clone(),
        pattern: v.pattern.clone(),
        listed: v.list,
        fewest: (v.fewest > 0).then_some(v.fewest),
        capacity: v.capacity,
        choices: v.choices.clone(),
        enumeration: v.enumeration.clone(),
        optional: v.optional,
        holds: v.target.clone(),
        kinds: kinds.collect(),
        subject: None,
        marked,
    }
}

fn scope(s: Scope) -> d::QueryScope {
    match s {
        Scope::Collection => d::QueryScope::Whole,
        Scope::Group => d::QueryScope::Group,
        Scope::Parent => d::QueryScope::Parent,
    }
}

fn order(o: &Option<(String, bool)>) -> Option<d::StoreOrder> {
    o.as_ref().map(|(field, descending)| d::StoreOrder {
        field: field.clone(),
        descending: *descending,
    })
}

fn filter(f: &Filter) -> d::StoreFilter {
    let (parameter, day, constants) = match &f.operand {
        Operand::Parameter { name, day } => (Some(name.clone()), *day, Vec::new()),
        Operand::Constant(c) => (None, false, vec![c.clone()]),
        Operand::Texts(all) => {
            let text = |t: &String| d::Constant {
                kind: d::ConstantKind::Text,
                text: t.clone(),
            };
            (None, false, all.iter().map(text).collect())
        }
    };
    d::StoreFilter {
        field: f.field.clone(),
        operator: match f.op {
            "==" => d::FilterOperator::Equal,
            "!=" => d::FilterOperator::NotEqual,
            "<" => d::FilterOperator::Less,
            "<=" => d::FilterOperator::LessOrEqual,
            ">" => d::FilterOperator::Greater,
            ">=" => d::FilterOperator::GreaterOrEqual,
            _ => d::FilterOperator::OneOf,
        },
        parameter,
        constants,
        day,
    }
}

fn query(s: &Schema, q: &Query) -> d::StoreQuery {
    let class = |i: usize| s.collections[i].class.clone();
    let target = &s.collections[q.target];
    let given = q.projection.as_ref().and_then(|(name, _)| {
        let mut fields = target.fields.iter();
        fields.find(|f| &f.value.name == name)
    });
    d::StoreQuery {
        name: q.name.clone(),
        title: q.words.clone(),
        description: q
            .description
            .as_deref()
            .map(|d| d.trim_end_matches('.').to_string()),
        owner: class(q.owner),
        target: class(q.target),
        scope: scope(q.scope),
        parameters: q
            .params
            .iter()
            .map(|p| contract(s, &q.name, p, false))
            .collect(),
        filters: q.filters.iter().map(filter).collect(),
        order: order(&q.order),
        page: q.page,
        beside: q.beside.as_ref().map(|b: &Beside| d::BesideDocument {
            row: row_name(q),
            answer: b.answer.clone(),
            field: b.field.clone(),
            source: class(b.collection),
            optional: b.optional,
            order: order(&b.key),
        }),
        projection: given.map(|f| field(s, f)),
        distinct: q.projection.as_ref().is_some_and(|(_, distinct)| *distinct),
        branches: q
            .branches
            .iter()
            .map(|b| d::QueryBranch {
                lookup: b.lookup.as_ref().map(|l| d::StoreLookup {
                    reference: l.reference.clone(),
                    source: class(l.collection),
                    scope: scope(l.scope),
                    parent: l.parent,
                }),
                filters: b.filters.iter().map(filter).collect(),
            })
            .collect(),
    }
}

fn right(r: &ClassRight) -> d::StoreRight {
    d::StoreRight {
        actor: r.actor.clone(),
        source: r.on.clone(),
        via: r.via.clone(),
        up: r.up as i64,
    }
}

fn rights(r: &Rights) -> d::StoreRights {
    let holder = |h: &Holder| d::StoreHolder {
        source: h.cls.clone(),
        user: h.user.clone(),
        parts: h.parts.clone(),
        values: h
            .values
            .iter()
            .map(|(field, value)| d::HolderValue {
                field: field.clone(),
                value: value.clone(),
            })
            .collect(),
    };
    d::StoreRights {
        holders: r
            .holders
            .iter()
            .map(|(actor, hs)| d::ActorHolders {
                actor: actor.clone(),
                holders: hs.iter().map(holder).collect(),
            })
            .collect(),
        generals: r
            .specific
            .iter()
            .map(|(actor, kinds)| d::ActorKinds {
                actor: actor.clone(),
                kinds: kinds.iter().cloned().collect(),
            })
            .collect(),
        rights: r
            .rights
            .iter()
            .map(|((class, action), rs)| d::ActionRights {
                target: class.clone(),
                action: action.clone(),
                rights: rs.iter().map(right).collect(),
            })
            .collect(),
        queries: r
            .queries
            .iter()
            .map(|(query, rs)| d::QueryRights {
                query: query.clone(),
                rights: rs
                    .iter()
                    .map(|x| d::AskedRight {
                        actor: x.actor.clone(),
                        objects: x
                            .objects
                            .iter()
                            .map(|(p, place)| d::AskedObject {
                                parameter: p.clone(),
                                right: right(place),
                            })
                            .collect(),
                        caller: x.caller.clone(),
                    })
                    .collect(),
            })
            .collect(),
        creators: r
            .creators
            .iter()
            .map(|(class, fields)| d::CreatorFields {
                source: class.clone(),
                fields: fields.clone(),
            })
            .collect(),
    }
}

/// The class of a query's rows: `RunsUsingRow`.
fn row_name(q: &Query) -> String {
    let words = q.name.split('_').filter(|w| !w.is_empty());
    let camel: String = words.map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    camel + "Row"
}
