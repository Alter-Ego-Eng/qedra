//! The hand-written reading of requirements, queries, operations, state
//! machines, associations, actors and rights (before step 56b), kept for
//! the tests only, as [`super::declarations`].

use super::super::classes::lowercase_words;
use super::super::machines::time_passes;
use super::super::*;

impl Parser<'_> {
    /// `Requirement "NAME" [for a CLASS][, refining "P" and "Q"]` then `.`,
    /// or `:` and the elements that meet it.
    pub(super) fn requirement(&mut self) -> Result<Decl, Error> {
        self.word("Requirement")?;
        let name_pos = self.pos();
        let name = self.requirement_name()?;
        let context = if self.eat_word("for") {
            self.lower_article()?;
            Some(self.upper("a class name")?)
        } else if self.recover && (self.is_word("a") || self.is_word("an")) {
            // `for` left out (`Requirement "X" a Pump:`): reported, and the
            // rest read as if it were there, so the items are checked too.
            self.probe(self.i, Probe::Word("for"));
            let e = self.error_value("\"for\"");
            self.errors.push(e);
            self.lower_article()?;
            Some(self.upper("a class name")?)
        } else {
            None
        };
        let mut refines = Vec::new();
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("refining")?;
            loop {
                let pos = self.pos();
                refines.push((self.requirement_name()?, pos));
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        let mut items = Vec::new();
        let description;
        if self.at(&Tok::Period) {
            self.bump();
            description = self.description();
        } else {
            self.punct(Tok::Colon)?;
            description = self.description();
            loop {
                // Each item recovers on its own, as transitions do.
                let start = self.i;
                let item = self.punct(Tok::Dash).and_then(|()| self.trace_item());
                match item {
                    Ok(item) => items.push(item),
                    Err(e) if self.recover && start < self.i && *self.peek() != Tok::Eof => {
                        self.errors.push(e);
                        self.skip_item(start);
                        self.mark_skipped(start);
                    }
                    Err(e) => return Err(e),
                }
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
        }
        Ok(Decl::Requirement(Box::new(RequirementDecl {
            name,
            name_pos,
            context,
            refines,
            items,
            description,
        })))
    }

    /// The name of a scenario, in quotes, and where it is.
    pub(super) fn scenario_name(&mut self) -> Result<(String, Pos), Error> {
        let pos = self.pos();
        let Tok::Str(name) = self.peek().clone() else {
            return self.error("the scenario name in quotes");
        };
        self.bump();
        if !lowercase_words(&name) {
            return Err(Error::at(
                pos,
                "a scenario name is lowercase words separated by single spaces",
            ));
        }
        Ok((name, pos))
    }

    /// `Scenario "NAME" for a CLASS[, checking "R" and "S"]:`, what is given,
    /// and a step a line (step 65h).
    pub(super) fn scenario(&mut self) -> Result<Decl, Error> {
        self.word("Scenario")?;
        let (name, name_pos) = self.scenario_name()?;
        self.word("for")?;
        self.lower_article()?;
        let context = self.upper("a class name")?;
        let mut checking = Vec::new();
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("checking")?;
            loop {
                let pos = self.pos();
                checking.push((self.requirement_name()?, pos));
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        self.punct(Tok::Colon)?;
        let description = self.description();
        let mut given = Vec::new();
        self.punct(Tok::Dash)?;
        if self.eat_word("given") {
            loop {
                self.word("the")?;
                let attribute = self.name("an attribute name")?;
                self.word("is")?;
                self.word("equal")?;
                self.word("to")?;
                given.push((attribute, self.factor()?));
                if !self.eat_word("and") {
                    break;
                }
            }
            self.punct(Tok::Dash)?;
        }
        let mut steps = vec![self.step()?];
        while self.at(&Tok::Dash) {
            self.bump();
            steps.push(self.step()?);
        }
        Ok(Decl::Scenario(Box::new(ScenarioDecl {
            name,
            name_pos,
            context,
            checking,
            given,
            steps,
            description,
        })))
    }

    /// `on EVENT with V as the P and …, then it is STATE and CONDITION`.
    fn step(&mut self) -> Result<StepDecl, Error> {
        let mut args = Vec::new();
        let (event, after) = if self.eat_word("after") {
            let (ms, pos) = self.tuml_duration()?;
            (time_passes(pos), Some(ms))
        } else {
            self.word("on")?;
            let event = self.name("an event name")?;
            if self.eat_word("with") {
                loop {
                    let value = self.factor()?;
                    self.word("as")?;
                    self.word("the")?;
                    args.push((self.name("a parameter name")?, value));
                    if !self.eat_word("and") {
                        break;
                    }
                }
            }
            (event, None)
        };
        let (mut refused, mut state, mut holds) = (false, None, None);
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("then")?;
            if self.eat_word("it") {
                self.word("is")?;
                refused = self.eat_word("refused");
                if !refused {
                    state = Some(self.upper("a state name")?);
                    if self.eat_word("and") {
                        holds = Some(self.condition()?);
                    }
                }
            } else {
                holds = Some(self.condition()?);
            }
        }
        Ok(StepDecl {
            event,
            after,
            args,
            refused,
            state,
            holds,
            description: self.description(),
        })
    }

    /// Lowercase words up to `of` (not included): a name in a query's result.
    pub(super) fn name_before_of(&mut self, what: &'static str) -> Result<Name, Error> {
        self.probe(self.i, Probe::Name(what));
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek() {
            if !is_name_word(w) || w == "of" {
                break;
            }
            words.push(w.clone());
            self.bump();
        }
        if words.is_empty() {
            return self.error(what);
        }
        Ok(Name { words, pos })
    }

    /// `Query NAME [for a CLASS] [with P (T) and …]:` then `[the [distinct]
    /// NAME of] each (CLASS | NAME of the NAME) [such that CONDITION]
    /// [, ordered by the KEY [, highest first]] [, in pages of at most N].`
    pub(super) fn query(&mut self) -> Result<Decl, Error> {
        self.word("Query")?;
        let mut name = self.name("a query name")?;
        // `for` ends the name when a class follows: `… for a Sampler`.
        let context = if name.words.len() > 1
            && name.words.last().is_some_and(|w| w == "for")
            && (self.is_word("a") || self.is_word("an"))
        {
            name.words.pop();
            self.lower_article()?;
            Some(self.upper("a class name")?)
        } else {
            // An article here follows a missing `for` (`… readings a Sampler`).
            if self.is_word("a") || self.is_word("an") {
                self.probe(self.i, Probe::Word("for"));
            }
            None
        };
        let mut params = Vec::new();
        if self.eat_word("with") {
            loop {
                let p = self.name("a parameter name")?;
                self.punct(Tok::LParen)?;
                params.push(self.param_type(p, false)?);
                self.punct(Tok::RParen)?;
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        self.punct(Tok::Colon)?;
        let (mut projection, mut distinct) = (None, false);
        if self.eat_word("the") {
            if self.is_word("distinct")
                && matches!(self.peek_at(1), Tok::Word(w) if is_name_word(w))
            {
                self.bump();
                distinct = true;
            }
            projection = Some(self.name_before_of("an attribute name")?);
            self.word("of")?;
        }
        self.word("each")?;
        let (mut selects, mut element, mut list, mut follows) = (None, None, None, None);
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            selects = Some(self.upper("a class name")?);
            // `each Part reachable through the components`: the end followed.
            if self.eat_word("reachable") {
                self.word("through")?;
                self.word("the")?;
                follows = Some(self.name("an association end name")?);
            }
        } else {
            let start = self.i;
            element = Some(self.name_before_of("the name of an element")?);
            if !matches!(self.peek(), Tok::Word(w) if w == "of") {
                // No `of`: the word was meant as a class (`each rOder`).
                self.i = start;
                self.upper("a class name")?;
            }
            self.word("of")?;
            self.word("the")?;
            list = Some(self.name("a list attribute")?);
        }
        // `each use of the uses with its run`.
        let joined = if self.eat_word("with") {
            self.word("its")?;
            Some(self.name("an association end name")?)
        } else {
            None
        };
        let condition = if self.eat_word("such") {
            self.word("that")?;
            Some(self.condition()?)
        } else {
            None
        };
        // `, ordered by the total[, highest first]` (step 27).
        let mut ordering = None;
        let mut page = None;
        let mut through = None;
        if self.at(&Tok::Comma) {
            self.punct(Tok::Comma)?;
            if self.is_word("in") {
                page = Some(self.pages()?);
            } else {
                self.word("ordered")?;
                self.word("by")?;
                self.word("the")?;
                let key = self.name_before_of("an attribute name")?;
                if self.eat_word("of") {
                    self.word("the")?;
                    through = Some(self.name("an association end name")?);
                }
                let mut descending = false;
                if self.at(&Tok::Comma) {
                    self.punct(Tok::Comma)?;
                    if self.is_word("in") {
                        page = Some(self.pages()?);
                    } else {
                        self.word("highest")?;
                        self.word("first")?;
                        descending = true;
                        if self.at(&Tok::Comma) {
                            self.punct(Tok::Comma)?;
                            page = Some(self.pages()?);
                        }
                    }
                }
                ordering = Some((key, descending));
            }
        }
        self.punct(Tok::Period)?;
        let description = self.description();
        Ok(Decl::Query(Box::new(QueryDecl {
            name,
            context,
            params,
            projection,
            distinct,
            selects,
            follows,
            element,
            list,
            condition,
            ordering,
            page,
            joined,
            through,
            description,
        })))
    }

    /// `in pages of at most N`.
    pub(super) fn pages(&mut self) -> Result<i64, Error> {
        for w in ["in", "pages", "of", "at", "most"] {
            self.word(w)?;
        }
        if let Tok::Number(n) = self.peek()
            && let Ok(n) = n.parse()
        {
            self.bump();
            return Ok(n);
        }
        self.error("the most answers of a page (a whole number)")
    }

    /// `Operation NAME [with P (T) and …] gives T [or refuses].`
    pub(super) fn operation_decl(&mut self) -> Result<Decl, Error> {
        self.word("Operation")?;
        if let Tok::Str(s) = self.peek().clone() {
            let pos = self.pos();
            self.bump();
            return self.defined_in_code(CodeDeclKind::Operation, s, true, pos);
        }
        let mut name = self.name("an operation name")?;
        if self.is_word("is") {
            let text = name.words.join(" ");
            return self.defined_in_code(CodeDeclKind::Operation, text, false, name.pos);
        }
        // `for` ends the name when a class follows: `… for a Pool`.
        let context = if name.words.len() > 1
            && name.words.last().is_some_and(|w| w == "for")
            && (self.is_word("a") || self.is_word("an"))
        {
            name.words.pop();
            self.lower_article()?;
            Some(self.upper("a class name")?)
        } else {
            None
        };
        let mut params = Vec::new();
        if self.eat_word("with") {
            loop {
                let p = self.name("a parameter name")?;
                self.punct(Tok::LParen)?;
                params.push(self.param_type(p, true)?);
                self.punct(Tok::RParen)?;
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        let pos = self.pos();
        self.word("gives")?;
        let result = self.param_type(
            Name {
                words: vec!["result".into()],
                pos,
            },
            false,
        )?;
        if result.mark.is_some() {
            return Err(Error::at(
                pos,
                "a result has the mark of its kind (\"gives email address\"): only parameters and attributes state one",
            ));
        }
        let refuses = if self.eat_word("or") {
            self.word("refuses")?;
            true
        } else {
            false
        };
        // `, decreasing the n:`: a body that calls the operation itself.
        let measure = if self.at(&Tok::Comma) {
            self.bump();
            self.word("decreasing")?;
            self.word("the")?;
            let n = self.name("a parameter name")?;
            if !self.at(&Tok::Colon) {
                return Err(Error::at(
                    self.pos(),
                    "expected \":\": only an operation with a body calls itself, so only one has a measure",
                ));
            }
            Some(n)
        } else {
            None
        };
        let mut cases = Vec::new();
        let description;
        if self.at(&Tok::Colon) {
            self.bump();
            description = self.description();
            loop {
                cases.push(self.case()?);
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
        } else {
            self.punct(Tok::Period)?;
            description = self.description();
        }
        Ok(Decl::Operation {
            name,
            params,
            result: Box::new(result),
            refuses,
            measure,
            context,
            description,
            cases,
        })
    }

    /// `- VALUE if CONDITION`, `- VALUE otherwise`, `- refuses if CONDITION`.
    pub(super) fn case(&mut self) -> Result<CaseDecl, Error> {
        let pos = self.pos();
        self.punct(Tok::Dash)?;
        let result = if self.eat_word("refuses") {
            None
        } else {
            Some(self.value()?)
        };
        let mut kind = None;
        let condition = if self.eat_word("otherwise") {
            None
        } else if self.eat_word("if") {
            // `the e is a Binary`: a kind test, seen ahead as `the`, name
            // words, `is`, an article and a capitalised word.
            if self.kind_test_ahead() {
                self.word("the")?;
                let param = self.name("a parameter name")?;
                self.word("is")?;
                self.lower_article()?;
                kind = Some((param, self.upper("a kind of object")?));
                if self.eat_word("and") {
                    Some(self.condition()?)
                } else {
                    None
                }
            } else {
                Some(self.condition()?)
            }
        } else {
            return self.error("\"if\" or \"otherwise\"");
        };
        Ok(CaseDecl {
            kind,
            condition,
            result,
            pos,
        })
    }

    pub(super) fn statemachine(&mut self, full: bool) -> Result<Decl, Error> {
        self.word("State")?;
        self.word("machine")?;
        let name = self.upper("a state machine name")?;
        self.word("for")?;
        self.lower_article()?;
        let context = self.upper("a type name")?;
        self.punct(Tok::Colon)?;
        let description = self.description();
        let mut states = Vec::new();
        if full || (self.at(&Tok::Dash) && self.is_word_at(1, "states")) {
            self.punct(Tok::Dash)?;
            self.word("states")?;
            self.punct(Tok::Colon)?;
            if self.at(&Tok::Dash) {
                // Long form: one state per line, each with an optional description.
                while self.at(&Tok::Dash) && matches!(self.peek_at(1), Tok::Word(w) if is_upper(w))
                {
                    self.bump();
                    let mut s = self.state()?;
                    s.description = self.description();
                    states.push(s);
                }
            } else {
                states.push(self.state()?);
                while self.at(&Tok::Comma) {
                    self.bump();
                    states.push(self.state()?);
                }
            }
        }
        let mut transitions = Vec::new();
        let mut actions = Vec::new();
        while self.at(&Tok::Dash) {
            let start = self.i;
            let read = if self.is_word_at(1, "inside") {
                self.inner_states().map(|s| {
                    states.extend(s);
                    None
                })
            } else if self.is_word_at(1, "leaving") || self.is_word_at(1, "entering") {
                self.state_action().map(|a| {
                    actions.push(a);
                    None
                })
            } else {
                self.transition().map(Some)
            };
            match read {
                Ok(None) => {}
                Ok(Some(t)) => transitions.push(t),
                // At the end there is nothing to resume at (and what the end
                // allows stays as the error found it, for completion).
                Err(e) if self.recover && *self.peek() != Tok::Eof => {
                    self.errors.push(e);
                    self.skip_item(start);
                    self.mark_skipped(start);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(Decl::StateMachine {
            name,
            context,
            states,
            actions,
            transitions,
            description,
        })
    }

    pub(super) fn state(&mut self) -> Result<StateDecl, Error> {
        let name = self.upper("a state name")?;
        let (mut initial, mut is_final) = (false, false);
        let mut synonyms = Vec::new();
        // `(initial)`, `(final)`, `(also called Active)`, `(initial, also
        // called Waiting)` (step 37a).
        if self.at(&Tok::LParen) {
            self.bump();
            if !self.is_word("also") {
                if self.eat_word("initial") {
                    initial = true;
                    if self.eat_word("and") {
                        self.word("final")?;
                        is_final = true;
                    }
                } else if self.eat_word("final") {
                    is_final = true;
                } else {
                    return self.error("\"initial\", \"final\" or \"also called\"");
                }
                if self.at(&Tok::Comma) {
                    self.bump();
                    self.also_called_upper("another name of the state", &mut synonyms)?;
                }
            } else {
                self.also_called_upper("another name of the state", &mut synonyms)?;
            }
            self.punct(Tok::RParen)?;
        }
        Ok(StateDecl {
            name,
            initial,
            is_final,
            description: None,
            synonyms,
            container: None,
        })
    }

    /// `- inside Running: Priming (initial), Delivering` (step 42a).
    fn inner_states(&mut self) -> Result<Vec<StateDecl>, Error> {
        self.punct(Tok::Dash)?;
        self.word("inside")?;
        let container = self.upper("a state name")?;
        self.punct(Tok::Colon)?;
        let mut states = Vec::new();
        if self.at(&Tok::Dash) {
            while self.at(&Tok::Dash) && matches!(self.peek_at(1), Tok::Word(w) if is_upper(w)) {
                self.bump();
                let mut s = self.state()?;
                s.description = self.description();
                states.push(s);
            }
        } else {
            states.push(self.state()?);
            while self.at(&Tok::Comma) {
                self.bump();
                states.push(self.state()?);
            }
        }
        for s in &mut states {
            s.container = Some(container.clone());
        }
        Ok(states)
    }

    /// `- entering Running, …` and `- leaving Running, …` (step 42a).
    fn state_action(&mut self) -> Result<ActionDecl, Error> {
        let pos = self.pos();
        self.punct(Tok::Dash)?;
        let leaving = self.is_word("leaving");
        self.bump();
        let state = self.upper("a state name")?;
        self.punct(Tok::Comma)?;
        let (effects, updates, calls) = self.effects()?;
        Ok(ActionDecl {
            leaving,
            state,
            effects,
            updates,
            calls,
            pos,
            description: self.description(),
        })
    }

    pub(super) fn transition(&mut self) -> Result<TransitionDecl, Error> {
        let pos = self.pos();
        self.punct(Tok::Dash)?;
        let (mut event, way) = self.trigger()?;
        if way.completion {
            event.pos = pos;
        }
        let mut params = Vec::new();
        if way == Way::default() && self.eat_word("with") {
            loop {
                let p = self.name("a parameter name")?;
                self.punct(Tok::LParen)?;
                params.push(self.param_type(p, false)?);
                self.punct(Tok::RParen)?;
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        self.punct(Tok::Comma)?;
        let (source, stays, target) = self.moves()?;
        let guard = if self.eat_word("if") {
            Some(self.condition()?)
        } else {
            None
        };
        let (mut effects, mut updates, mut calls) = (Vec::new(), Vec::new(), Vec::new());
        let mut afterwards = None;
        // After the target and the condition, a comma is `, then` (the
        // effects) or `, afterwards` (the postcondition).
        if self.at(&Tok::Comma) && !self.is_word_at(1, "afterwards") {
            self.bump();
            self.word("then")?;
            (effects, updates, calls) = self.effects()?;
        }
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("afterwards")?;
            afterwards = Some(self.condition()?);
        }
        Ok(TransitionDecl {
            event,
            after: way.after,
            completion: way.completion,
            params,
            source,
            stays,
            target,
            guard,
            effects,
            updates,
            calls,
            afterwards,
            pos,
            description: self.description(),
        })
    }

    /// `set the X to …`, `add … to the L`, `clear the L`, joined by `and`.
    #[allow(clippy::type_complexity)]
    fn effects(
        &mut self,
    ) -> Result<(Vec<(Name, Expr)>, Vec<(Name, Option<Expr>)>, Vec<CallDecl>), Error> {
        let (mut effects, mut updates, mut calls) = (Vec::new(), Vec::new(), Vec::new());
        loop {
            if self.eat_word("add") {
                let value = self.value()?;
                self.word("to")?;
                self.word("the")?;
                updates.push((self.name("a list attribute name")?, Some(value)));
            } else if self.eat_word("clear") {
                self.word("the")?;
                updates.push((self.name("a list attribute name")?, None));
            } else {
                self.word("set")?;
                self.word("the")?;
                let target = self.name("an attribute name")?;
                self.word("to")?;
                if self.is_word("the") && self.is_word_at(1, "result") && self.is_word_at(2, "of") {
                    calls.push(self.call_by_hand(target)?);
                } else {
                    effects.push((target, self.value()?));
                }
            }
            if !self.eat_word("and") {
                return Ok((effects, updates, calls));
            }
        }
    }

    /// `the result of OPERATION [with (ARG, …)] [or refuse]`, after `set the X to`.
    pub(super) fn call_by_hand(&mut self, target: Name) -> Result<CallDecl, Error> {
        self.word("the")?;
        self.word("result")?;
        self.word("of")?;
        let operation = self.name("an operation name")?;
        let mut args = Vec::new();
        if self.eat_word("with") {
            self.punct(Tok::LParen)?;
            loop {
                args.push(self.value()?);
                if self.at(&Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.punct(Tok::RParen)?;
        }
        let refuse = if self.eat_word("or") {
            self.word("refuse")?;
            true
        } else {
            false
        };
        Ok(CallDecl {
            target,
            operation,
            args,
            refuse,
        })
    }

    pub(super) fn association(&mut self) -> Result<Decl, Error> {
        self.word("Association")?;
        let name = self.upper("an association name")?;
        self.punct(Tok::Colon)?;
        let description = self.description();
        let mut ends = Vec::new();
        let mut readings = Vec::new();
        while self.at(&Tok::Dash) {
            self.bump();
            // `- the house contains the spaces`: a reading, after the ends.
            if self.is_word("the") {
                let pos = self.pos();
                self.bump();
                let mut words = Vec::new();
                while let Tok::Word(w) = self.peek().clone() {
                    if self.tokens[self.i].pos.line != pos.line {
                        break;
                    }
                    self.bump();
                    words.push(w);
                }
                readings.push(ReadingDecl { words, pos });
                continue;
            }
            if !readings.is_empty() {
                return self
                    .error("\"- the …\": the readings of an association come after its ends");
            }
            let end_name = self.name("an association end name")?;
            // `- spaces, also called rooms: list of Space` (step 37a).
            let synonyms = self.other_lower_names("another name of the end")?;
            self.punct(Tok::Colon)?;
            let mult = self.multiplicity()?;
            let participant = self.upper("a type name")?;
            ends.push(EndDecl {
                name: end_name,
                synonyms,
                mult,
                participant,
                description: self.description(),
            });
        }
        if ends.len() < 2 {
            return self.error("\"-\" (an association has at least two ends)");
        }
        Ok(Decl::Association {
            name,
            ends,
            readings,
            description,
        })
    }

    /// `A[n] NAME is an actor [and a kind of NAME]` then `.` or `, held by:`
    /// and the holders.
    pub(super) fn actor(&mut self) -> Result<Decl, Error> {
        self.article()?;
        let name = self.upper("an actor name")?;
        self.word("is")?;
        self.word("an")?;
        self.word("actor")?;
        let general = if self.eat_word("and") {
            self.word("a")?;
            self.word("kind")?;
            self.word("of")?;
            Some(self.upper("the actor it is a kind of")?)
        } else {
            None
        };
        let (holders, description) = if self.at(&Tok::Comma) {
            self.bump();
            self.word("held")?;
            self.word("by")?;
            self.punct(Tok::Colon)?;
            let description = self.description();
            let mut holders = vec![self.holder()?];
            while self.at(&Tok::Dash) {
                holders.push(self.holder()?);
            }
            (holders, description)
        } else {
            self.punct(Tok::Period)?;
            (Vec::new(), self.description())
        };
        Ok(Decl::Actor(Box::new(ActorDecl {
            name,
            general,
            holders,
            description,
        })))
    }

    /// `- every caller`, `- the NAME of a CLASS`, or `- the NAME of each
    /// ELEMENT of the LIST of a CLASS [such that CONDITION]`.
    pub(super) fn holder(&mut self) -> Result<HolderDecl, Error> {
        self.punct(Tok::Dash)?;
        let pos = self.pos();
        let mut h = HolderDecl {
            pos,
            attribute: None,
            element: None,
            list: None,
            class: None,
            condition: None,
        };
        if self.eat_word("every") {
            self.word("caller")?;
            return Ok(h);
        }
        self.word("the")?;
        h.attribute = Some(self.name_before_of("the attribute that names the caller")?);
        self.word("of")?;
        if self.eat_word("each") {
            h.element = Some(self.element_name()?);
            self.word("of")?;
            self.word("the")?;
            h.list = Some(self.name_before_of("a list attribute")?);
            self.word("of")?;
        }
        self.lower_article()?;
        h.class = Some(self.upper("a class name")?);
        if h.element.is_some() && self.eat_word("such") {
            self.word("that")?;
            h.condition = Some(self.condition()?);
        }
        Ok(h)
    }

    /// `A[n] ACTOR may ACTIONS a CLASS [of its END].` or `A[n] ACTOR may
    /// query the QUERY [of its END] [with the caller as the PARAMETER].`
    pub(super) fn right(&mut self) -> Result<Decl, Error> {
        self.article()?;
        let actor = self.upper("an actor name")?;
        self.word("may")?;
        let mut r = RightDecl {
            actor,
            actions: Vec::new(),
            class: None,
            owner_end: None,
            query: None,
            caller: None,
            description: None,
        };
        if self.is_word("query") && self.is_word_at(1, "the") {
            self.bump();
            self.bump();
            let mut q = self.name("a query name")?;
            // A name may hold an `of` (`the memberships of user`); `of its`
            // ends it, and the words after are the end's.
            let its = q.words.windows(2).position(|w| w == ["of", "its"]);
            if let Some(k) = its.filter(|&k| k > 0) {
                let words = q.words.split_off(k).split_off(2);
                if words.is_empty() {
                    return self.error("an association end name");
                }
                let pos = self.tokens[self.i - words.len()].pos;
                r.owner_end = Some(Name { words, pos });
            }
            r.query = Some(q);
            if self.eat_word("with") {
                self.word("the")?;
                self.word("caller")?;
                self.word("as")?;
                self.word("the")?;
                r.caller = Some(self.name("a parameter name")?);
            }
        } else {
            // `create, change and delete`: commas, then `and` before the
            // last.
            r.actions
                .push(self.name("an action (create, read, change, delete or an event)")?);
            if self.at(&Tok::Comma) || self.is_word("and") {
                while self.at(&Tok::Comma) {
                    self.bump();
                    r.actions.push(self.name("an action")?);
                }
                self.word("and")?;
                r.actions.push(self.name("an action")?);
            }
            self.lower_article()?;
            r.class = Some(self.upper("a class name")?);
            if self.eat_word("of") {
                self.word("its")?;
                r.owner_end = Some(self.name("an association end name")?);
            }
        }
        self.punct(Tok::Period)?;
        r.description = self.description();
        Ok(Decl::Right(Box::new(r)))
    }
}
