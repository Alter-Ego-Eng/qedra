//! Resolving a whole document, declaration by declaration.

use super::*;

impl Resolver {
    pub(super) fn run(&mut self, doc: &Document, used: &[Model]) -> Model {
        let r = self;
        // Types of used models first: same indexes as in `model.classes`
        // below, stripped at the end.
        let mut imported_enums = Vec::new();
        let mut imported_classes = Vec::new();
        let mut imported_formats = Vec::new();
        for m in used {
            for f in &m.formats {
                // A shipped kind is the same in every model that names it.
                if r.names.insert(f.name.clone()) {
                    r.origin.insert(f.name.clone(), m.name.clone());
                    r.formats.insert(f.name.clone(), f.clone());
                    if !f.shipped {
                        imported_formats.push(f.clone());
                    }
                }
            }
            for e in &m.enums {
                if r.names.insert(e.name.clone()) {
                    r.origin.insert(e.name.clone(), m.name.clone());
                    r.enums.insert(
                        e.name.clone(),
                        e.literals.iter().map(|l| l.name.clone()).collect(),
                    );
                    r.value_synonyms.insert(
                        e.name.clone(),
                        e.literals
                            .iter()
                            .flat_map(|l| l.synonyms.iter().map(|s| (s.clone(), l.name.clone())))
                            .collect(),
                    );
                    imported_enums.push(e.clone());
                } else {
                    r.note(Error::at(
                        doc.name.pos,
                        format!(
                            "{} is declared by both {} and {}: a model cannot use both",
                            e.name, r.origin[&e.name], m.name
                        ),
                    ));
                }
            }
            for c in &m.classes {
                if r.names.insert(c.name.clone()) {
                    r.origin.insert(c.name.clone(), m.name.clone());
                    r.classes.insert(c.name.clone(), imported_classes.len());
                    r.supers.insert(c.name.clone(), c.superclass.clone());
                    imported_classes.push(c.clone());
                } else {
                    r.note(Error::at(
                        doc.name.pos,
                        format!(
                            "{} is declared by both {} and {}: a model cannot use both",
                            c.name, r.origin[&c.name], m.name
                        ),
                    ));
                }
            }
        }
        // Types of other models named before they are known (`An Attribute
        // is defined in Qed.`): classes without attributes, to refer to.
        for decl in &doc.decls {
            if let Decl::Code {
                kind: syntax::CodeDeclKind::Type,
                name,
                pos,
                model: Some(m),
                ..
            } = decl
            {
                if r.names.insert(name.clone()) {
                    r.origin.insert(name.clone(), m.text.clone());
                    r.forward.insert(name.clone());
                    r.classes.insert(name.clone(), imported_classes.len());
                    r.supers.insert(name.clone(), None);
                    imported_classes.push(crate::ir::Class {
                        synonyms: Vec::new(),
                        id: name.clone(),
                        name: name.clone(),
                        r#abstract: false,
                        superclass: None,
                        attrs: Vec::new(),
                        invariants: Vec::new(),
                        statemachine: None,
                        description: None,
                        derived: Vec::new(),
                        owners: Vec::new(),
                    });
                } else {
                    r.note(Error::at(
                        *pos,
                        format!("{name} is already declared: it needs no declaration here"),
                    ));
                }
            }
        }
        let (n_enums, n_classes) = (imported_enums.len(), imported_classes.len());
        let n_formats = imported_formats.len();
        r.declare_types(doc, n_classes);
        for decl in &doc.decls {
            if let Decl::Derived { name, context, .. } = decl {
                r.derived
                    .insert(format!("{}.{}", context.text, camel(&name.words)));
            }
        }
        let mut model = Model {
            formats: imported_formats,
            text_maximum: r.text_maximum,
            ir_version: IR_VERSION,
            name: doc.name.text.clone(),
            version: doc.version,
            description: doc.description.clone(),
            enums: imported_enums,
            classes: imported_classes,
            associations: Vec::new(),
            operations: Vec::new(),
            queries: Vec::new(),
            requirements: Vec::new(),
            uses: Vec::new(),
            libraries: Vec::new(),
            declared: Vec::new(),
            instances: Vec::new(),
            preferences: Vec::new(),
            actors: Vec::new(),
            rights: Vec::new(),
            scenarios: Vec::new(),
            examples: Vec::new(),
        };
        for (list, out, what) in [
            (&doc.uses, &mut model.uses, "model"),
            (&doc.libraries, &mut model.libraries, "library"),
        ] {
            for u in list {
                if u.text == doc.name.text && what == "model" {
                    r.note(Error::at(u.pos, "a model does not use itself"));
                } else if out.contains(&u.text) {
                    r.note(Error::at(
                        u.pos,
                        format!("{what} \"{}\" is named twice", u.text),
                    ));
                } else {
                    out.push(u.text.clone());
                }
            }
        }
        // Enumerations and classes first, so rules and state machines can refer to them.
        for decl in &doc.decls {
            match decl {
                Decl::Enum {
                    name,
                    literals,
                    description,
                } => {
                    let mut e = r.enumeration(name, literals);
                    e.description = description.clone();
                    model.enums.push(e);
                }
                Decl::Format { .. } => model.formats.push(texts::declared(decl)),
                Decl::Class {
                    name,
                    synonyms,
                    is_abstract,
                    superclass,
                    attrs,
                    description,
                    owners,
                } => {
                    let mut c = r.class(name, synonyms, *is_abstract, superclass.as_ref(), attrs);
                    c.description = description.clone();
                    c.owners = r.owners(owners);
                    model.classes.push(c);
                }
                _ => {}
            }
        }
        r.check_inheritance(&model, doc);
        // Elements defined in code: known by their kind and symbol only.
        for decl in &doc.decls {
            if let Decl::Code {
                kind,
                name,
                quoted,
                pos,
                description,
                model: elsewhere,
            } = decl
            {
                let code = if *quoted || *kind == syntax::CodeDeclKind::Type {
                    name.clone()
                } else {
                    name.replace(' ', "_")
                };
                if code.is_empty() || code.contains('"') {
                    r.note(Error::at(
                        *pos,
                        "a symbol in code is not empty and has no quotes",
                    ));
                    continue;
                }
                let id = code_id(*kind, &code);
                let kind = match kind {
                    syntax::CodeDeclKind::Type => CodeKind::Type,
                    syntax::CodeDeclKind::Operation => CodeKind::Operation,
                };
                if model.declared.iter().any(|d| d.id == id && d.kind == kind) {
                    r.note(Error::at(
                        *pos,
                        format!("\"{name}\" is already defined in code"),
                    ));
                    continue;
                }
                model.declared.push(CodeElement {
                    id: id.clone(),
                    name: id,
                    kind,
                    code,
                    description: description.clone(),
                    model: elsewhere.as_ref().map(|m| m.text.clone()),
                });
            }
        }
        // Operations before state machines, which call them.
        for decl in &doc.decls {
            if let Decl::Operation {
                name,
                params,
                result,
                refuses,
                measure,
                context,
                description,
                cases,
            } = decl
            {
                let Some(id) = r.ok(r.name(name)) else {
                    continue;
                };
                // `for a Pool`: the body reads the attributes of the class.
                let class = match context {
                    Some(c) => match r.ok(r.own_class_index(c)) {
                        Some(i) => Some(i),
                        None => continue,
                    },
                    None => None,
                };
                let context = class.map(|i| model.classes[i].id.clone());
                if model.operations.iter().any(|o| o.id == id)
                    || model
                        .declared
                        .iter()
                        .any(|d| d.id == id && d.kind == CodeKind::Operation)
                {
                    r.note(Error::at(
                        name.pos,
                        format!("operation \"{}\" is already declared", name.words.join(" ")),
                    ));
                    continue;
                }
                let mut ps: Vec<Parameter> = Vec::new();
                for p in params {
                    let Some(q) = r.ok(r.param(p)) else {
                        r.fail(format!("{id}({})", camel(&p.name.words)));
                        continue;
                    };
                    if ps.iter().any(|o| o.name == q.name) {
                        r.note(Error::at(p.name.pos, "parameter declared twice"));
                        continue;
                    }
                    ps.push(q);
                }
                let result = r.ok(r.param(result));
                // `decreasing the n`: a parameter of the operation; its body
                // may then call the operation itself (the gate proves that
                // the n decreases, `L.Measure`).
                let measure = measure.as_ref().and_then(|n| {
                    let m = r.ok(r.name(n))?;
                    if ps.iter().any(|p| p.name == m) {
                        Some(m)
                    } else {
                        r.note(Error::at(
                            n.pos,
                            format!(
                                "the operation has no parameter \"{}\" to decrease",
                                n.words.join(" ")
                            ),
                        ));
                        None
                    }
                });
                *r.recursive.borrow_mut() = match (&measure, &result) {
                    (Some(m), Some(res)) => Some(Operation {
                        id: id.clone(),
                        name: id.clone(),
                        params: ps.clone(),
                        result: res.clone(),
                        refuses: *refuses,
                        measure: Some(m.clone()),
                        context: context.clone(),
                        description: None,
                        cases: Vec::new(),
                    }),
                    _ => None,
                };
                // A body sees the operation's parameters, and the attributes
                // of its class if it has one.
                let scope = Scope {
                    model: &model,
                    class,
                    params: &ps,
                    post: false,
                    bound: None,
                };
                let mut body = Vec::new();
                for c in cases {
                    // `if the e is a Binary`: in the case, the decreasing
                    // parameter is read as that kind (step 35e).
                    let mut narrowed = None;
                    let mut kind = None;
                    if let Some((param, k)) = &c.kind {
                        match r.case_kind(&model, &ps, measure.as_deref(), param, k) {
                            Ok(p) => {
                                kind = Some(k.text.clone());
                                narrowed = Some(p);
                            }
                            Err(e) => {
                                r.note(e);
                                continue;
                            }
                        }
                    }
                    let scope = match &narrowed {
                        Some(p) => Scope {
                            params: p,
                            ..scope.clone()
                        },
                        None => scope.clone(),
                    };
                    let condition = c.condition.as_ref().map(|g| r.expr(&scope, g)).transpose();
                    let value = c.result.as_ref().map(|v| r.expr(&scope, v)).transpose();
                    if let (Some(condition), Some(result)) = (r.ok(condition), r.ok(value)) {
                        body.push(Case {
                            kind,
                            condition,
                            result,
                        });
                    }
                }
                *r.recursive.borrow_mut() = None;
                let Some(result) = result else {
                    continue;
                };
                model.operations.push(Operation {
                    id: id.clone(),
                    name: id,
                    params: ps,
                    result,
                    refuses: *refuses,
                    measure,
                    context,
                    description: description.clone(),
                    cases: body,
                });
            }
        }
        // Associations before derived values, rules and state machines,
        // which follow them (`the name of the customer`, step 28d).
        for decl in &doc.decls {
            if let Decl::Association {
                name,
                ends,
                readings,
                description,
            } = decl
            {
                if let Err(e) = r.declare_unique(&name.text, name.pos) {
                    r.note(e);
                    continue;
                }
                let mut out = Vec::new();
                let mut seen = BTreeSet::new();
                for end in ends {
                    let Some(end_name) = r.ok(r.name(&end.name)) else {
                        continue;
                    };
                    if !seen.insert(end_name.clone()) {
                        r.note(Error::at(end.name.pos, "association end declared twice"));
                        continue;
                    }
                    let participant = r
                        .classes
                        .get(&end.participant.text)
                        .map(|_| end.participant.text.clone());
                    let Some(participant) = participant else {
                        r.note(
                            Error::at(
                                end.participant.pos,
                                format!("unknown class {}", end.participant.text),
                            )
                            .about(&end.participant.text, r.class_names()),
                        );
                        continue;
                    };
                    let synonyms = end.synonyms.iter().filter_map(|n| r.name(n).ok()).collect();
                    out.push(AssociationEnd {
                        id: format!("{}.{}", name.text, end_name),
                        name: end_name,
                        participant,
                        multiplicity: multiplicity(end.mult, None, None),
                        description: end.description.clone(),
                        synonyms,
                    });
                }
                // An end skipped for its own problem leaves the association
                // unusable: reading any of its ends (`the customer`) is a
                // follow-on problem, whatever the class.
                if out.len() < ends.len() {
                    for end in ends {
                        if let Ok(n) = r.name(&end.name) {
                            r.fail(format!("*.{n}"));
                        }
                    }
                }
                let readings = if out.len() == ends.len() {
                    super::readings::declared(&out, readings).unwrap_or_else(|e| {
                        r.note(e);
                        Vec::new()
                    })
                } else {
                    Vec::new()
                };
                model.associations.push(Association {
                    id: name.text.clone(),
                    name: name.text.clone(),
                    ends: out,
                    readings,
                    description: description.clone(),
                });
            }
        }
        // Derived values, in the order written: each sees the attributes of
        // its class and the derived values before it, so none depends on
        // itself.
        for decl in &doc.decls {
            let Decl::Derived {
                name,
                context,
                value,
                description,
            } = decl
            else {
                continue;
            };
            let Some(idx) = r.ok(r.own_class_index(context)) else {
                continue;
            };
            let n = camel(&name.words);
            let id = format!("{}.{n}", context.text);
            if r.find_attr(&model, Some(idx), &n).is_some()
                || r.find_derived(&model, Some(idx), &n).is_some()
            {
                r.note(Error::at(
                    name.pos,
                    format!(
                        "{} already has \"{}\": give the derived value another name",
                        context.text,
                        name.words.join(" ")
                    ),
                ));
                continue;
            }
            let scope = Scope {
                model: &model,
                class: Some(idx),
                params: &[],
                post: false,
                bound: None,
            };
            let Some(value) = r.ok(r.expr(&scope, value)) else {
                r.fail(id);
                continue;
            };
            model.classes[idx].derived.push(Derived {
                id,
                name: n,
                value,
                description: description.clone(),
            });
        }
        for decl in &doc.decls {
            match decl {
                Decl::Rule {
                    name,
                    name_pos,
                    context,
                    params,
                    condition,
                    description,
                } => {
                    let Some(idx) = r.ok(r.own_class_index(context)) else {
                        continue;
                    };
                    let words: Vec<String> = name.split(' ').map(str::to_string).collect();
                    let rule_name = camel(&words);
                    let id = format!("{}.{}", context.text, rule_name);
                    if model.classes[idx].invariants.iter().any(|i| i.id == id) {
                        r.note(Error::at(
                            *name_pos,
                            format!("rule \"{name}\" is already declared for {}", context.text),
                        ));
                        continue;
                    }
                    let mut ps: Vec<Parameter> = Vec::new();
                    for p in params {
                        let Some(x) = r.ok(r.param(p)) else {
                            continue;
                        };
                        if ps.iter().any(|o| o.name == x.name) {
                            r.note(Error::at(p.name.pos, "parameter declared twice"));
                            continue;
                        }
                        ps.push(x);
                    }
                    if ps.len() < params.len() {
                        continue;
                    }
                    let scope = Scope {
                        model: &model,
                        class: Some(idx),
                        params: &ps,
                        post: false,
                        bound: None,
                    };
                    let Some(expr) = r.ok(r.expr(&scope, condition)) else {
                        continue;
                    };
                    model.classes[idx].invariants.push(Invariant {
                        id,
                        name: rule_name,
                        params: ps,
                        expr,
                        description: description.clone(),
                    });
                }
                Decl::StateMachine {
                    name,
                    context,
                    states,
                    actions,
                    transitions,
                    description,
                } => {
                    let Some(idx) = r.ok(r.own_class_index(context)) else {
                        continue;
                    };
                    if model.classes[idx].statemachine.is_some() {
                        r.note(Error::at(
                            name.pos,
                            format!("{} already has a state machine", context.text),
                        ));
                        continue;
                    }
                    let Some(mut sm) =
                        r.statemachine(&model, idx, name, states, actions, transitions)
                    else {
                        continue;
                    };
                    sm.description = description.clone();
                    model.classes[idx].statemachine = Some(sm);
                }
                Decl::Association { .. }
                | Decl::Enum { .. }
                | Decl::Format { .. }
                | Decl::Class { .. }
                | Decl::Operation { .. }
                | Decl::Query(_)
                | Decl::Requirement(_)
                | Decl::Scenario(_)
                | Decl::Examples(_)
                | Decl::Derived { .. }
                | Decl::Instance(_)
                | Decl::Preference(_)
                | Decl::Actor(_)
                | Decl::Right(_)
                | Decl::TextMaximum { .. }
                | Decl::Code { .. } => {}
            }
        }
        // Queries after the associations they follow.
        for decl in &doc.decls {
            if let Decl::Query(q) = decl
                && let Some(query) = r.query(&model, q)
            {
                if model.queries.iter().any(|o| o.id == query.id) {
                    r.note(Error::at(
                        q.name.pos,
                        format!("query \"{}\" is already declared", q.name.words.join(" ")),
                    ));
                } else {
                    model.queries.push(query);
                }
            }
        }
        // Actors and their rights after the queries they name.
        r.actors(&mut model, doc);
        // Requirements last: they name every other kind of element.
        let names: Vec<String> = doc
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Requirement(q) => Some(q.name.clone()),
                _ => None,
            })
            .collect();
        for decl in &doc.decls {
            if let Decl::Requirement(q) = decl
                && let Some(req) = r.requirement(&model, doc, &names, q)
            {
                if model.requirements.iter().any(|o| o.id == req.id) {
                    r.note(Error::at(
                        q.name_pos,
                        format!("requirement \"{}\" is already declared", q.name),
                    ));
                } else {
                    model.requirements.push(req);
                }
            }
        }
        // Scenarios after the requirements they check.
        r.scenarios(&mut model, doc);
        r.examples(&mut model, doc);
        // Instances last: they name classes, attributes and the ends of
        // associations, of this model and of the models it uses.
        model.instances = r.instances(&model, used, doc);
        model.preferences = r.preferences(&model, used, doc);
        model.enums.drain(..n_enums);
        model.formats.drain(..n_formats);
        model.classes.drain(..n_classes);
        crate::kinds::add_shipped(&mut model);
        model
    }
}
