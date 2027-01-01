//! Other names of classes (step 37a): `A Customer, also called Client,
//! has:`. A class's synonym reads as the class wherever a class is named;
//! before resolving, every class name written as a synonym is replaced by
//! the class's own name, keeping its position. Synonyms of attributes are
//! found where attributes are (`Resolver::find_attr`).

use super::*;

/// Synonym -> class name, from the document and the models it uses; with
/// the problems: a synonym that is already a name, or of two classes.
fn table(doc: &Document, used: &[Model]) -> (BTreeMap<String, String>, Vec<Error>) {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for m in used {
        names.extend(m.enums.iter().map(|e| e.name.clone()));
        names.extend(m.classes.iter().map(|c| c.name.clone()));
        names.extend(m.associations.iter().map(|a| a.name.clone()));
    }
    for d in &doc.decls {
        match d {
            Decl::Enum { name, .. } | Decl::Class { name, .. } | Decl::Association { name, .. } => {
                names.insert(name.text.clone());
            }
            Decl::Code {
                kind: syntax::CodeDeclKind::Type,
                name,
                ..
            } => {
                names.insert(name.clone());
            }
            _ => {}
        }
    }
    let mut table = BTreeMap::new();
    let mut errors = Vec::new();
    for m in used {
        for c in &m.classes {
            for s in &c.synonyms {
                table.insert(s.clone(), c.name.clone());
            }
        }
    }
    for d in &doc.decls {
        let Decl::Class { name, synonyms, .. } = d else {
            continue;
        };
        for s in synonyms {
            if names.contains(&s.text) {
                errors.push(Error::at(
                    s.pos,
                    format!(
                        "{} is already the name of an element of the model: another name of {} must name nothing else",
                        s.text, name.text
                    ),
                ));
            } else if let Some(other) = table.get(&s.text) {
                errors.push(Error::at(
                    s.pos,
                    format!("{} is already another name of {other}", s.text),
                ));
            } else {
                table.insert(s.text.clone(), name.text.clone());
            }
        }
    }
    (table, errors)
}

/// The document with every class written by a synonym named by the class's
/// own name, and the problems with the synonyms declared.
pub(super) fn canonical(doc: &Document, used: &[Model]) -> (Document, Vec<Error>) {
    let (table, errors) = table(doc, used);
    let mut doc = doc.clone();
    if table.is_empty() {
        return (doc, errors);
    }
    let fix = |id: &mut Ident| {
        if let Some(c) = table.get(&id.text) {
            id.text.clone_from(c);
        }
    };
    let params = |ps: &mut Vec<ParamDecl>| {
        for p in ps {
            fix(&mut p.ty);
        }
    };
    for d in &mut doc.decls {
        match d {
            Decl::Class {
                superclass, attrs, ..
            } => {
                superclass.iter_mut().for_each(fix);
                for a in attrs {
                    fix(&mut a.spec.ty);
                }
            }
            Decl::Rule { context, .. } | Decl::Derived { context, .. } => fix(context),
            Decl::StateMachine {
                context,
                transitions,
                ..
            } => {
                fix(context);
                for t in transitions {
                    params(&mut t.params);
                }
            }
            Decl::Association { ends, .. } => {
                for e in ends {
                    fix(&mut e.participant);
                }
            }
            Decl::Operation {
                params: ps,
                result,
                context,
                cases,
                ..
            } => {
                params(ps);
                fix(&mut result.ty);
                context.iter_mut().for_each(fix);
                for c in cases {
                    if let Some((_, k)) = &mut c.kind {
                        fix(k);
                    }
                }
            }
            Decl::Query(q) => {
                q.context.iter_mut().for_each(fix);
                q.selects.iter_mut().for_each(fix);
                params(&mut q.params);
            }
            Decl::Requirement(r) => {
                r.context.iter_mut().for_each(fix);
                for item in &mut r.items {
                    if let syntax::TraceItem::Element(e) = item {
                        fix(e);
                    }
                }
            }
            Decl::Scenario(s) => fix(&mut s.context),
            Decl::Examples(x) => {
                if let syntax::ExamplesOf::Format(kind) = &mut x.of {
                    fix(kind);
                }
            }
            Decl::Instance(i) => fix(&mut i.class),
            Decl::Preference(p) => fix(&mut p.context),
            Decl::Actor(a) => a
                .holders
                .iter_mut()
                .for_each(|h| h.class.iter_mut().for_each(fix)),
            Decl::Right(r) => r.class.iter_mut().for_each(fix),
            Decl::Enum { .. }
            | Decl::Code { .. }
            | Decl::Format { .. }
            | Decl::TextMaximum { .. } => {}
        }
    }
    (doc, errors)
}
