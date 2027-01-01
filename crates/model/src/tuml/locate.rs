//! Source positions of model elements, keyed by IR identifier, so gate
//! diagnostics (which name elements) can point at a line of the `.tuml` text,
//! or of the patch that introduced the element.
//!
//! The identifiers are computed exactly as the resolver computes them; a test
//! checks that every element of the example models has a position.

use std::collections::BTreeMap;

use super::lexer::Pos;
use super::names::{camel, examples_id, scenario_id};
use super::syntax::{Decl, Document};

/// Element identifier to the position of the name that introduces it.
pub type SourceMap = BTreeMap<String, Pos>;

/// The elements one declaration declares, itself and its parts.
pub(crate) fn of(d: &Decl) -> SourceMap {
    let mut map = positions(&Document {
        name: super::syntax::Ident {
            text: String::new(),
            pos: Pos::default(),
        },
        version: 1,
        uses: Vec::new(),
        libraries: Vec::new(),
        description: None,
        decls: vec![d.clone()],
        lines: Vec::new(),
    });
    map.remove("");
    map
}

pub fn positions(doc: &Document) -> SourceMap {
    let mut map = SourceMap::new();
    let mut put = |id: String, pos: Pos| {
        map.entry(id).or_insert(pos);
    };
    put(doc.name.text.clone(), doc.name.pos);
    for decl in &doc.decls {
        match decl {
            Decl::Preference(p) => {
                let words: Vec<String> = p.name.split(' ').map(str::to_string).collect();
                put(format!("{}.{}", p.context.text, camel(&words)), p.name_pos);
            }
            Decl::Instance(i) => {
                put(i.name.text.clone(), i.name.pos);
                for s in &i.slots {
                    put(
                        format!("{}.{}", i.name.text, camel(&s.name.words)),
                        s.name.pos,
                    );
                }
            }
            Decl::TextMaximum { .. } => {}
            Decl::Format { name, .. } => put(name.text.clone(), name.pos),
            Decl::Enum { name, literals, .. } => {
                put(name.text.clone(), name.pos);
                for l in literals {
                    put(format!("{}.{}", name.text, l.name.text), l.name.pos);
                }
            }
            Decl::Code {
                kind,
                name,
                quoted,
                pos,
                ..
            } => {
                let code = if *quoted || *kind == super::syntax::CodeDeclKind::Type {
                    name.clone()
                } else {
                    name.replace(' ', "_")
                };
                put(super::resolve::code_id(*kind, &code), *pos);
            }
            Decl::Class { name, attrs, .. } => {
                put(name.text.clone(), name.pos);
                for a in attrs {
                    put(
                        format!("{}.{}", name.text, camel(&a.name.words)),
                        a.name.pos,
                    );
                }
            }
            Decl::Rule {
                name,
                name_pos,
                context,
                ..
            } => {
                let words: Vec<String> = name.split(' ').map(str::to_string).collect();
                put(format!("{}.{}", context.text, camel(&words)), *name_pos);
            }
            Decl::Derived { name, context, .. } => {
                put(format!("{}.{}", context.text, camel(&name.words)), name.pos);
            }
            Decl::StateMachine {
                name,
                context,
                states,
                actions,
                transitions,
                ..
            } => {
                let sm = format!("{}.{}", context.text, name.text);
                put(sm.clone(), name.pos);
                for s in states {
                    put(format!("{sm}.{}", s.name.text), s.name.pos);
                }
                for a in actions {
                    put(format!("{sm}[{}]", a.words()), a.pos);
                }
                for t in transitions {
                    let id = super::names::transition_id(
                        &sm,
                        &t.source.text,
                        &t.target.text,
                        &camel(&t.event.words),
                        t.way(),
                    );
                    put(id, t.pos);
                }
            }
            Decl::Operation { name, .. } => put(camel(&name.words), name.pos),
            Decl::Query(q) => put(format!("query.{}", camel(&q.name.words)), q.name.pos),
            Decl::Requirement(r) => put(format!("requirement.{}", r.name), r.name_pos),
            Decl::Scenario(s) => put(scenario_id(&s.name), s.name_pos),
            Decl::Examples(x) => put(examples_id(&x.of.id()), x.of.pos()),
            Decl::Actor(a) => put(a.name.text.clone(), a.name.pos),
            // `right.Editor.Project.team`, `right.Viewer.query.teamProjects`.
            Decl::Right(r) => {
                let what = match (&r.query, &r.class, &r.owner_end) {
                    (Some(q), _, Some(e)) => {
                        format!("query.{}.{}", camel(&q.words), camel(&e.words))
                    }
                    (Some(q), _, None) => format!("query.{}", camel(&q.words)),
                    (None, Some(c), Some(e)) => format!("{}.{}", c.text, camel(&e.words)),
                    (None, Some(c), None) => c.text.clone(),
                    (None, None, _) => String::new(),
                };
                put(format!("right.{}.{what}", r.actor.text), r.actor.pos);
            }
            Decl::Association { name, ends, .. } => {
                put(name.text.clone(), name.pos);
                for e in ends {
                    put(
                        format!("{}.{}", name.text, camel(&e.name.words)),
                        e.name.pos,
                    );
                }
            }
        }
    }
    map
}
