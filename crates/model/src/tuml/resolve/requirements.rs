//! Requirements and what they trace to.

use super::*;

impl Resolver {
    /// A requirement: what it refines and the identifiers of the elements
    /// that meet it. `names`: every requirement of the model.
    pub(super) fn requirement(
        &self,
        model: &Model,
        doc: &Document,
        names: &[String],
        q: &syntax::RequirementDecl,
    ) -> Option<Requirement> {
        if q.description.is_none() {
            self.note(Error::at(
                q.name_pos,
                format!(
                    "requirement \"{}\" says what it requires in a description (\">\") right after its first line",
                    q.name
                ),
            ));
            return None;
        }
        let class = match &q.context {
            Some(c) => Some(self.ok(self.class_index(c))?),
            None => None,
        };
        let mut refines: Vec<String> = Vec::new();
        for (name, pos) in &q.refines {
            let id = format!("requirement.{name}");
            if !names.contains(name) {
                self.note(
                    Error::at(
                        inside_quotes(*pos),
                        format!(
                            "requirement \"{}\" refines \"{name}\", which does not exist",
                            q.name
                        ),
                    )
                    .about(name.clone(), names.iter().cloned()),
                );
            } else if *name == q.name {
                self.note(Error::at(*pos, "a requirement does not refine itself"));
            } else if refines.contains(&id) {
                self.note(Error::at(*pos, format!("\"{name}\" is named twice")));
            } else {
                refines.push(id);
            }
        }
        let mut satisfied_by: Vec<String> = Vec::new();
        for item in &q.items {
            let traced = self.trace_item(model, class, item).map_err(|mut e| {
                // An element written in the model but skipped because of
                // its own problem: a follow-on, not reported again.
                if written(doc, model, q.context.as_ref(), item) {
                    self.quiet.borrow_mut().push(e.pos);
                }
                e.message = format!(
                    "requirement \"{}\" names an element that does not exist: {} (if a change removed it, remove it from the requirement or name what meets the requirement now)",
                    q.name, e.message
                );
                e
            });
            let Some(id) = self.ok(traced) else {
                continue;
            };
            if satisfied_by.contains(&id) {
                self.note(Error::at(
                    item_pos(item),
                    "this element is named twice in the requirement",
                ));
            } else {
                satisfied_by.push(id);
            }
        }
        Some(Requirement {
            id: format!("requirement.{}", q.name),
            name: q.name.clone(),
            context: q.context.as_ref().map(|c| c.text.clone()),
            satisfied_by,
            refines,
            description: q.description.clone(),
        })
    }

    /// The identifier of the element a requirement's item names.
    pub(super) fn trace_item(
        &self,
        model: &Model,
        class: Option<usize>,
        item: &syntax::TraceItem,
    ) -> Result<String, Error> {
        use syntax::TraceItem as T;
        if let T::Element(e) = item {
            let known = self.classes.contains_key(&e.text)
                || self.enums.contains_key(&e.text)
                || model.associations.iter().any(|a| a.id == e.text);
            if known {
                return Ok(e.text.clone());
            }
            let mut all: Vec<String> = self.classes.keys().cloned().collect();
            all.extend(self.enums.keys().cloned());
            all.extend(model.associations.iter().map(|a| a.id.clone()));
            return Err(self.missing(
                &e.text,
                Error::at(
                    e.pos,
                    format!("there is no class, enumeration or association {}", e.text),
                )
                .about(e.text.clone(), all),
            ));
        }
        if let T::Operation(n) = item {
            let id = self.name(n)?;
            let mut all = model.operations.iter().map(|o| o.id.clone()).chain(
                model
                    .declared
                    .iter()
                    .filter(|d| d.kind == CodeKind::Operation)
                    .map(|d| d.id.clone()),
            );
            if all.any(|o| o == id) {
                return Ok(id);
            }
            let all = model.operations.iter().map(|o| words(&o.name));
            return Err(Error::at(
                n.pos,
                format!("there is no operation \"{}\"", n.words.join(" ")),
            )
            .about(n.words.join(" "), all));
        }
        if let T::Query(n) = item {
            let id = format!("query.{}", self.name(n)?);
            if model.queries.iter().any(|q| q.id == id) {
                return Ok(id);
            }
            let all = model.queries.iter().map(|q| words(&q.name));
            return Err(Error::at(
                n.pos,
                format!("there is no query \"{}\"", n.words.join(" ")),
            )
            .about(n.words.join(" "), all));
        }
        let Some(idx) = class else {
            return Err(Error::at(
                item_pos(item),
                "a requirement names the rules, attributes, states and transitions of the class it is for: write \"for a CLASS\" after its name",
            ));
        };
        let c = &model.classes[idx];
        let machine = |pos: Pos| {
            c.statemachine
                .as_ref()
                .ok_or_else(|| Error::at(pos, format!("{} has no state machine", c.name)))
        };
        match item {
            T::Attribute(n) => {
                let name = self.name(n)?;
                match self.find_attr(model, class, &name) {
                    Some(a) => Ok(a.id.clone()),
                    None => Err(self.missing_attr(
                        model,
                        class,
                        &name,
                        Error::at(
                            n.pos,
                            format!("{} has no attribute \"{}\"", c.name, n.words.join(" ")),
                        )
                        .about(n.words.join(" "), self.attr_names(model, class, false)),
                    )),
                }
            }
            T::Rule(text, pos) => {
                let w: Vec<String> = text.split(' ').map(str::to_string).collect();
                let id = format!("{}.{}", c.name, camel(&w));
                if c.invariants.iter().any(|i| i.id == id) {
                    Ok(id)
                } else {
                    Err(Error::at(
                        inside_quotes(*pos),
                        format!("{} has no rule \"{text}\"", c.name),
                    )
                    .about(text.clone(), c.invariants.iter().map(|i| words(&i.name))))
                }
            }
            T::StateMachine(m) => {
                let sm = machine(m.pos)?;
                if sm.name == m.text {
                    Ok(sm.id.clone())
                } else {
                    Err(Error::at(
                        m.pos,
                        format!(
                            "the state machine of {} is {}, not {}",
                            c.name, sm.name, m.text
                        ),
                    )
                    .about(m.text.clone(), [sm.name.clone()]))
                }
            }
            T::State(st) => {
                let sm = machine(st.pos)?;
                match sm
                    .states
                    .iter()
                    .find(|x| x.name == st.text || x.synonyms.contains(&st.text))
                {
                    Some(x) => Ok(x.id.clone()),
                    None => Err(
                        Error::at(st.pos, format!("{} has no state {}", sm.name, st.text))
                            .about(st.text.clone(), sm.states.iter().map(|x| x.name.clone())),
                    ),
                }
            }
            T::Transition {
                event,
                way,
                source,
                target,
                pos,
            } => {
                let sm = machine(*pos)?;
                let id = transition_id(
                    &sm.id,
                    &source.text,
                    &target.text,
                    &self.name(event)?,
                    *way,
                );
                let states: Vec<String> = sm.states.iter().map(|x| x.name.clone()).collect();
                if sm.transitions.iter().any(|t| t.id == id) {
                    Ok(id)
                } else if let Some(bad) = [source, target]
                    .into_iter()
                    .find(|x| !states.contains(&x.text))
                {
                    Err(
                        Error::at(bad.pos, format!("{} has no state {}", sm.name, bad.text))
                            .about(bad.text.clone(), states),
                    )
                } else if !sm
                    .transitions
                    .iter()
                    .any(|t| t.event.name == camel(&event.words))
                {
                    let events = sm.transitions.iter().map(|t| words(&t.event.name));
                    Err(Error::at(
                        event.pos,
                        format!("{} has no event \"{}\"", sm.name, event.words.join(" ")),
                    )
                    .about(event.words.join(" "), events))
                } else {
                    Err(Error::at(
                        *pos,
                        format!(
                            "{} has no transition \"{}, {}\"",
                            sm.name,
                            trigger_words(&camel(&event.words), *way),
                            move_words(&source.text, &target.text, *way)
                        ),
                    ))
                }
            }
            T::Element(_) | T::Operation(_) | T::Query(_) => unreachable!("handled above"),
        }
    }
}
