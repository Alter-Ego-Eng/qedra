//! Scenarios (step 65h): what happens to one object, step by step. The
//! resolver names what is written; the gate checks the values, and that the
//! scenario comes true on the model (catalogue entries SC.*).

use super::*;
use crate::ir::{Assignment, Scenario, ScenarioStep, StepValue};
use crate::tuml::names::{TICK, scenario_id};

impl Resolver {
    pub(super) fn scenarios(&self, model: &mut Model, doc: &Document) {
        for decl in &doc.decls {
            let Decl::Scenario(s) = decl else {
                continue;
            };
            let Some(made) = self.scenario(model, s) else {
                continue;
            };
            if model.scenarios.iter().any(|o| o.id == made.id) {
                self.note(Error::at(
                    s.name_pos,
                    format!("scenario \"{}\" is already declared", s.name),
                ));
            } else {
                model.scenarios.push(made);
            }
        }
    }

    /// One scenario; every problem in it is noted.
    fn scenario(&self, model: &Model, s: &syntax::ScenarioDecl) -> Option<Scenario> {
        let before = self.errors.borrow().len();
        let class = self.ok(self.class_index(&s.context))?;
        let scope = Scope {
            model,
            class: Some(class),
            params: &[],
            post: false,
            bound: None,
        };
        let said = format!("scenario \"{}\"", s.name);
        let checking = self.checking(model, &said, "checks", &s.checking);
        let mut given = Vec::new();
        for (name, value) in &s.given {
            let attr = self.ok(self.given_attr(&scope, name));
            let value = self.ok(self.said(name.pos, value));
            if let (Some(target), Some(value)) = (attr, value) {
                given.push(Assignment { target, value });
            }
        }
        let steps: Vec<ScenarioStep> = s
            .steps
            .iter()
            .filter_map(|st| self.step(&scope, st))
            .collect();
        if self.errors.borrow().len() > before {
            return None;
        }
        Some(Scenario {
            id: scenario_id(&s.name),
            name: crate::tuml::names::last_segment(&scenario_id(&s.name)).to_string(),
            class: model.classes[class].id.clone(),
            checking,
            given,
            steps,
            description: s.description.clone(),
        })
    }

    /// The requirements that a scenario, or examples, check; `said` is who
    /// checks them, as an error calls it.
    pub(super) fn checking(
        &self,
        model: &Model,
        said: &str,
        checks: &str,
        names: &[(String, Pos)],
    ) -> Vec<String> {
        let mut checking: Vec<String> = Vec::new();
        for (name, pos) in names {
            let id = format!("requirement.{name}");
            if !model.requirements.iter().any(|r| r.id == id) {
                let all = model.requirements.iter().map(|r| r.name.clone());
                let why =
                    format!("{said} {checks} the requirement \"{name}\", which does not exist");
                self.note(Error::at(inside_quotes(*pos), why).about(name.clone(), all));
            } else if checking.contains(&id) {
                self.note(Error::at(*pos, format!("\"{name}\" is named twice")));
            } else {
                checking.push(id);
            }
        }
        checking
    }

    /// The attribute a value is given to.
    fn given_attr(&self, scope: &Scope<'_>, name: &Name) -> Result<String, Error> {
        let n = self.name(name)?;
        if let Some(a) = self.find_attr(scope.model, scope.class, &n) {
            return Ok(a.id.clone());
        }
        let class = scope.class.map_or("", |c| &scope.model.classes[c].name);
        let written = name.words.join(" ");
        let e = Error::at(name.pos, format!("{class} has no attribute \"{written}\""));
        let all = self.attr_names(scope.model, scope.class, false);
        Err(self.missing_attr(scope.model, scope.class, &n, e.about(written, all)))
    }

    /// A value of a scenario: as it is, never computed.
    fn said(&self, pos: Pos, value: &syntax::Expr) -> Result<Expr, Error> {
        use syntax::Expr as S;
        let plain = match value {
            S::Number(..) | S::Bool(_) | S::Upper(_) => true,
            S::Negative(inner) => matches!(inner.as_ref(), S::Number(..)),
            _ => false,
        };
        if plain {
            return self.literal(value);
        }
        Err(Error::at(
            pos,
            "a scenario gives a value as it is: a whole number, true, false or a value of an enumeration, never one computed from others",
        ))
    }

    fn step(&self, scope: &Scope<'_>, st: &syntax::StepDecl) -> Option<ScenarioStep> {
        let class = scope.class?;
        let c = &scope.model.classes[class];
        let Some(sm) = &c.statemachine else {
            self.note(self.missing(
                &c.name,
                Error::at(
                    st.event.pos,
                    format!("{} has no state machine: nothing happens to it", c.name),
                ),
            ));
            return None;
        };
        let event = self.ok(self.name(&st.event))?;
        let args = match st.after {
            Some(_) => {
                if !sm.transitions.iter().any(|t| t.after.is_some()) {
                    self.note(Error::at(
                        st.event.pos,
                        format!("no transition of {} waits for time to pass", sm.name),
                    ));
                }
                Vec::new()
            }
            None => self.step_values(sm, &event, st)?,
        };
        let state = match &st.state {
            None => None,
            Some(s) => {
                let named = |x: &&State| x.name == s.text || x.synonyms.contains(&s.text);
                let Some(x) = sm.states.iter().find(named) else {
                    self.note(
                        Error::at(s.pos, format!("{} has no state {}", sm.name, s.text))
                            .about(s.text.clone(), sm.states.iter().map(|x| x.name.clone())),
                    );
                    return None;
                };
                Some(x.id.clone())
            }
        };
        let holds = match &st.holds {
            None => None,
            Some(e) => Some(self.ok(self.expr(scope, e))?),
        };
        Some(ScenarioStep {
            event,
            args,
            after: st.after,
            refused: st.refused,
            states: state.into_iter().collect(),
            holds,
            description: st.description.clone(),
        })
    }

    /// The values a step gives to the parameters of its event, in the order
    /// the event has them.
    fn step_values(
        &self,
        sm: &StateMachine,
        event: &str,
        st: &syntax::StepDecl,
    ) -> Option<Vec<StepValue>> {
        let known = sm
            .transitions
            .iter()
            .find(|t| t.event.name == event && t.after.is_none() && !t.completion);
        let Some(t) = known.filter(|_| event != TICK) else {
            let written = st.event.words.join(" ");
            let events = sm
                .transitions
                .iter()
                .filter(|t| t.after.is_none() && !t.completion);
            self.note(
                Error::at(
                    st.event.pos,
                    format!("{} has no event \"{written}\"", sm.name),
                )
                .about(written, events.map(|t| words(&t.event.name))),
            );
            return None;
        };
        let params = &t.event.params;
        let mut values: Vec<(usize, StepValue)> = Vec::new();
        for (name, value) in &st.args {
            let n = self.ok(self.name(name))?;
            let Some(i) = params.iter().position(|p| p.name == n) else {
                let written = name.words.join(" ");
                self.note(
                    Error::at(
                        name.pos,
                        format!(
                            "the event \"{}\" has no parameter \"{written}\"",
                            words(event)
                        ),
                    )
                    .about(written, params.iter().map(|p| words(&p.name))),
                );
                return None;
            };
            if values.iter().any(|v| v.0 == i) {
                self.note(Error::at(
                    name.pos,
                    format!("the {} has two values", name.words.join(" ")),
                ));
                return None;
            }
            let value = self.ok(self.said(name.pos, value))?;
            values.push((i, StepValue { name: n, value }));
        }
        let missing: Vec<String> = params
            .iter()
            .enumerate()
            .filter(|(i, _)| !values.iter().any(|v| v.0 == *i))
            .map(|(_, p)| format!("the {}", words(&p.name)))
            .collect();
        if !missing.is_empty() {
            self.note(Error::at(
                st.event.pos,
                format!(
                    "the event \"{}\" needs a value for {}: write \"on {} with 1 as {}\"",
                    words(event),
                    missing.join(" and "),
                    words(event),
                    missing[0]
                ),
            ));
            return None;
        }
        values.sort_by_key(|v| v.0);
        Some(values.into_iter().map(|v| v.1).collect())
    }
}
