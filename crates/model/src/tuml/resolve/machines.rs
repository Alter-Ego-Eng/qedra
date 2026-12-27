//! State machines: states, transitions, guards, effects and calls.

use super::*;

/// The state of that name, or of that other name (step 37a).
fn position(states: &[State], name: &str) -> Option<usize> {
    states.iter().position(|o| o.name == name).or_else(|| {
        states
            .iter()
            .position(|o| o.synonyms.iter().any(|s| s == name))
    })
}

fn unknown_state(s: &Ident, states: &[State]) -> Error {
    Error::at(s.pos, format!("unknown state {}", s.text))
        .about(&s.text, states.iter().map(|o| o.name.clone()))
}

impl Resolver {
    pub(super) fn statemachine(
        &self,
        model: &Model,
        class: usize,
        name: &Ident,
        states: &[syntax::StateDecl],
        actions: &[syntax::ActionDecl],
        transitions: &[syntax::TransitionDecl],
    ) -> Option<StateMachine> {
        let class_name = &model.classes[class].name;
        let sm_id = format!("{class_name}.{}", name.text);
        let mut out_states: Vec<State> = Vec::new();
        let mut initial = None;
        for s in self.nested(name, states) {
            if out_states.iter().any(|o: &State| o.name == s.name.text) {
                self.note(Error::at(
                    s.name.pos,
                    format!("state {} is listed twice", s.name.text),
                ));
                continue;
            }
            let id = format!("{sm_id}.{}", s.name.text);
            // A state that contains it, already made: containers come first.
            let around = s.container.as_ref().and_then(|c| {
                let i = position(&out_states, &c.text)?;
                Some(&mut out_states[i])
            });
            let parent = around.as_ref().map(|c| c.id.clone());
            if s.initial {
                let (first, of) = match around {
                    Some(c) => (&mut c.inner_initial, format!(" inside {}", c.name)),
                    None => (&mut initial, String::new()),
                };
                if first.is_some() {
                    let e = format!("only one state{of} can be initial");
                    self.note(Error::at(s.name.pos, e));
                } else {
                    *first = Some(id.clone());
                }
            }
            out_states.push(State {
                id,
                name: s.name.text.clone(),
                r#final: s.is_final,
                description: s.description.clone(),
                synonyms: s.synonyms.iter().map(|i| i.text.clone()).collect(),
                parent,
                inner_initial: None,
                entry: None,
                exit: None,
            });
        }
        if initial.is_none() {
            self.note(Error::at(name.pos, "mark one state as (initial)"));
        }
        self.containers(states, &out_states);
        self.actions(model, class, actions, &mut out_states);
        let state_id = |s: &Ident| -> Result<String, Error> {
            // A state by its name, or by another name (step 37a).
            match position(&out_states, &s.text) {
                Some(i) => Ok(out_states[i].id.clone()),
                None => Err(unknown_state(s, &out_states)),
            }
        };
        let mut out_transitions: Vec<Transition> = Vec::new();
        for t in transitions {
            if let Some(tr) = self.transition(model, class, &sm_id, t, &state_id) {
                if out_transitions.iter().any(|o| o.id == tr.id) {
                    self.note(Error::at(t.pos, "this transition is declared twice"));
                    continue;
                }
                out_transitions.push(tr);
            }
        }
        Some(StateMachine {
            id: sm_id,
            name: name.text.clone(),
            initial: initial?,
            states: out_states,
            transitions: out_transitions,
            description: None,
        })
    }

    /// The states of a machine as the IR lists them: those of the machine,
    /// then those inside each state listed before, in the order written.
    fn nested<'s>(
        &self,
        machine: &Ident,
        states: &'s [syntax::StateDecl],
    ) -> Vec<&'s syntax::StateDecl> {
        let inside = |s: &syntax::StateDecl, c: &syntax::StateDecl| {
            s.container.as_ref().is_some_and(|x| {
                x.text == c.name.text || c.synonyms.iter().any(|o| o.text == x.text)
            })
        };
        let own = states.iter().filter(|s| s.container.is_none());
        let mut out: Vec<&syntax::StateDecl> = own.collect();
        if out.is_empty() && !states.is_empty() {
            self.note(Error::at(machine.pos, "every state is inside another one: list the states of the machine itself after \"- states:\""));
        }
        let mut k = 0;
        while let Some(c) = out.get(k).copied() {
            k += 1;
            // A name listed twice is noted when it is made; its states are
            // taken once.
            if out[..k - 1].iter().any(|o| o.name.text == c.name.text) {
                continue;
            }
            out.extend(states.iter().filter(|s| inside(s, c)));
        }
        out
    }

    /// Problems with the states others are inside of: unknown, or never
    /// reached from a state of the machine; and with those that hold others.
    fn containers(&self, written: &[syntax::StateDecl], made: &[State]) {
        let mut seen: Vec<&str> = Vec::new();
        for s in written {
            let Some(c) = &s.container else { continue };
            if seen.contains(&c.text.as_str()) {
                continue;
            }
            seen.push(&c.text);
            let Some(i) = position(made, &c.text) else {
                let e = if written.iter().any(|o| o.name.text == c.text) {
                    Error::at(c.pos, format!("{} is inside itself", c.text))
                } else {
                    unknown_state(c, made)
                };
                self.note(e);
                continue;
            };
            let c_made = &made[i];
            if c_made.r#final {
                self.note(Error::at(
                    c.pos,
                    format!("{0} is a final state, which holds no other state: put a final state inside {0} instead", c_made.name),
                ));
            } else if c_made.inner_initial.is_none() {
                self.note(Error::at(
                    c.pos,
                    format!(
                        "mark the state inside {} it starts in as (initial)",
                        c_made.name
                    ),
                ));
            }
        }
    }

    /// `entering Running, …` and `leaving Running, …`, put on their states.
    fn actions(
        &self,
        model: &Model,
        class: usize,
        actions: &[syntax::ActionDecl],
        states: &mut [State],
    ) {
        for a in actions {
            let Some(i) = position(states, &a.state.text) else {
                self.note(unknown_state(&a.state, states));
                continue;
            };
            if let Some(c) = a.calls.first() {
                self.note(Error::at(
                    c.target.pos,
                    format!(
                        "what a state does when it is entered or left cannot be refused: write \"set the {} to (the result of {} with …)\" for an operation that never refuses, or set it in the transitions",
                        c.target.words.join(" "),
                        c.operation.words.join(" ")
                    ),
                ));
                continue;
            }
            let scope = Scope {
                model,
                class: Some(class),
                params: &[],
                post: false,
                bound: None,
            };
            let (effect, updates) = self.changes(&scope, &a.effects, &a.updates);
            let place = if a.leaving {
                &mut states[i].exit
            } else {
                &mut states[i].entry
            };
            if place.is_some() {
                self.note(Error::at(
                    a.pos,
                    format!(
                        "\"{}\" is written twice: join what it does with \"and\"",
                        a.words()
                    ),
                ));
                continue;
            }
            *place = Some(StateAction {
                effect,
                updates,
                description: a.description.clone(),
            });
        }
    }

    /// Assignments and changes of lists.
    fn changes(
        &self,
        scope: &Scope,
        effects: &[(Name, syntax::Expr)],
        lists: &[(Name, Option<syntax::Expr>)],
    ) -> (Vec<Assignment>, Vec<ListUpdate>) {
        let (model, class) = (scope.model, scope.class);
        let mut effect = Vec::new();
        for (target, value) in effects {
            let attr = self.name(target).and_then(|tname| {
                self.find_attr(model, class, &tname).ok_or_else(|| {
                    let class_name = class.map_or("", |i| &model.classes[i].name);
                    self.missing_attr(
                        model,
                        class,
                        &tname,
                        Error::at(
                            target.pos,
                            format!(
                                "{class_name} has no attribute \"{}\"",
                                target.words.join(" ")
                            ),
                        )
                        .about(target.words.join(" "), self.attr_names(model, class, false)),
                    )
                })
            });
            let attr = self.ok(attr);
            let value = self.ok(self.expr(scope, value));
            if let (Some(attr), Some(value)) = (attr, value) {
                effect.push(Assignment {
                    target: attr.id.clone(),
                    value,
                });
            }
        }
        let mut updates = Vec::new();
        for (target, value) in lists {
            let attr = self.ok(self.list_attr(scope, target));
            let value = self.ok(value.as_ref().map(|v| self.expr(scope, v)).transpose());
            if let (Some(attr), Some(value)) = (attr, value) {
                updates.push(ListUpdate {
                    target: attr.id.clone(),
                    op: if value.is_some() {
                        ListOp::Append
                    } else {
                        ListOp::Clear
                    },
                    value,
                });
            }
        }
        (effect, updates)
    }

    /// One transition; every problem in it is noted (it is then skipped).
    pub(super) fn transition(
        &self,
        model: &Model,
        class: usize,
        sm_id: &str,
        t: &syntax::TransitionDecl,
        state_id: &dyn Fn(&Ident) -> Result<String, Error>,
    ) -> Option<Transition> {
        let class_name = &model.classes[class].name;
        let before = self.errors.borrow().len();
        let source = self.ok(state_id(&t.source));
        let target = self.ok(state_id(&t.target));
        let event = self.ok(self.name(&t.event));
        if t.after.is_none() && event.as_deref() == Some(super::super::names::TICK) {
            self.note(Error::at(
                t.event.pos,
                "\"time passes\" is the event of timed transitions (\"after 30 seconds, …\"): give this event another name",
            ));
        }
        if t.after.is_some()
            && self
                .find_attr(model, Some(class), crate::time::COUNTER)
                .is_some()
        {
            self.note(Error::at(
                t.event.pos,
                "a class with timed transitions keeps its time in the state in \"time in state\": rename that attribute",
            ));
        }
        if t.after.is_some() && t.stays {
            self.note(Error::at(
                t.pos,
                format!(
                    "the time spent in {0} goes on while it stays: a timed transition leaves its source (\"{0} becomes …\")",
                    t.source.text
                ),
            ));
        }
        if t.completion && t.stays && t.source.text == t.target.text {
            self.note(Error::at(
                t.pos,
                format!(
                    "{0} is finished and stays: say which state follows (\"when finished, {0} becomes …\")",
                    t.source.text
                ),
            ));
        }
        let mut params = Vec::new();
        for decl in &t.params {
            let p = &decl.name;
            let Some(pname) = self.ok(self.name(p)) else {
                continue;
            };
            if params.iter().any(|q: &Parameter| q.name == pname) {
                self.note(Error::at(p.pos, "parameter declared twice"));
                continue;
            }
            if self.find_attr(model, Some(class), &pname).is_some() {
                self.note(Error::at(
                    p.pos,
                    format!(
                        "parameter \"{}\" has the same name as an attribute",
                        p.words.join(" ")
                    ),
                ));
                continue;
            }
            if let Some(q) = self.ok(self.param(decl)) {
                params.push(q);
            }
        }
        let scope = Scope {
            model,
            class: Some(class),
            params: &params,
            post: false,
            bound: None,
        };
        let guard = self.ok(t.guard.as_ref().map(|g| self.expr(&scope, g)).transpose());
        let post_scope = Scope {
            post: true,
            bound: scope.bound.clone(),
            ..scope
        };
        let afterwards = self.ok(t
            .afterwards
            .as_ref()
            .map(|g| self.expr(&post_scope, g))
            .transpose());
        let (effect, updates) = self.changes(&scope, &t.effects, &t.updates);
        let mut calls = Vec::new();
        for c in &t.calls {
            let attr = self.name(&c.target).and_then(|tname| {
                self.find_attr(model, Some(class), &tname).ok_or_else(|| {
                    self.missing_attr(
                        model,
                        Some(class),
                        &tname,
                        Error::at(
                            c.target.pos,
                            format!(
                                "{class_name} has no attribute \"{}\"",
                                c.target.words.join(" ")
                            ),
                        )
                        .about(
                            c.target.words.join(" "),
                            self.attr_names(model, Some(class), false),
                        ),
                    )
                })
            });
            let attr = self.ok(attr);
            let op = self.name(&c.operation).and_then(|oname| {
                model
                    .operations
                    .iter()
                    .find(|o| o.id == oname)
                    .ok_or_else(|| {
                        Error::at(
                            c.operation.pos,
                            format!("there is no operation \"{}\"", c.operation.words.join(" ")),
                        )
                        .about(
                            c.operation.words.join(" "),
                            model.operations.iter().map(|o| words(&o.name)),
                        )
                    })
            });
            let op = self.ok(op);
            let args: Vec<Option<Expr>> = c
                .args
                .iter()
                .map(|a| self.ok(self.expr(&scope, a)))
                .collect();
            if let (Some(attr), Some(op)) = (attr, op)
                && args.iter().all(Option::is_some)
            {
                calls.push(Call {
                    target: attr.id.clone(),
                    operation: op.id.clone(),
                    args: args.into_iter().flatten().collect(),
                    refuse: c.refuse,
                });
            }
        }
        if self.errors.borrow().len() > before {
            return None;
        }
        let (source, target, event, guard, afterwards) =
            (source?, target?, event?, guard?, afterwards?);
        Some(Transition {
            id: transition_id(sm_id, &t.source.text, &t.target.text, &event, t.way()),
            after: t.after,
            completion: t.completion,
            stays: t.stays,
            source,
            target,
            event: Event {
                name: event,
                params: params.clone(),
            },
            guard,
            effect,
            updates,
            calls,
            afterwards,
            description: t.description.clone(),
        })
    }

    /// A reference to an attribute that does not resolve: a follow-on
    /// problem when the attribute (in the class or a superclass) was skipped.
    pub(super) fn missing_attr(
        &self,
        model: &Model,
        class: Option<usize>,
        name: &str,
        e: Error,
    ) -> Error {
        // Looked up as an attribute only where values are set or listed.
        if self.find_derived(model, class, name).is_some() {
            return Error::at(
                e.pos,
                format!(
                    "the {} is a derived value: it is computed from the others, never set",
                    words(name)
                ),
            );
        }
        // An end of an association skipped for its own problem (step 28d).
        let any = format!("*.{name}");
        if class.is_some() && self.failed.borrow().contains(&any) {
            return self.missing(&any, e);
        }
        let mut cur = class;
        while let Some(i) = cur {
            let c = &model.classes[i];
            let key = format!("{}.{name}", c.name);
            if self.failed.borrow().contains(&key) {
                return self.missing(&key, e);
            }
            if self.derived.contains(&key) {
                return Error::at(
                    e.pos,
                    format!(
                        "the {} is a derived value written later: write each derived value before the ones that use it; none may use itself",
                        words(name)
                    ),
                );
            }
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| self.classes.get(s).copied());
        }
        e
    }
}
