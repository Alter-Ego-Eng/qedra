//! The hand-written reading of scenarios (step 65h) and examples (step 65k),
//! kept for the tests only, as [`super::declarations`].

use super::super::machines::time_passes;
use super::super::*;

impl Parser<'_> {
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

    /// `Examples of WHAT[, checking "R" and "S"]:`, then one a line (step
    /// 65k).
    pub(super) fn examples(&mut self) -> Result<Decl, Error> {
        self.word("Examples")?;
        self.word("of")?;
        let of = self.examples_of()?;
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
        self.punct(Tok::Dash)?;
        let mut examples = vec![self.example()?];
        while self.at(&Tok::Dash) {
            self.bump();
            examples.push(self.example()?);
        }
        Ok(Decl::Examples(Box::new(ExamplesDecl {
            of,
            checking,
            examples,
            description,
        })))
    }

    /// `with V as the P and …, it gives V`, `it refuses`, `"TEXT" is one`.
    fn example(&mut self) -> Result<ExampleDecl, Error> {
        let (mut text, mut args, mut gives, mut refused) = (None, Vec::new(), None, false);
        let pos = self.pos();
        if let Tok::Str(s) = self.peek().clone() {
            self.bump();
            text = Some((s, pos));
            self.word("is")?;
            refused = self.eat_word("not");
            self.word("one")?;
        } else {
            if !self.is_word("it") && !self.is_word("with") {
                self.tuml_string("a text in quotes")?;
            }
            if self.eat_word("with") {
                loop {
                    let values = self.slot_values()?;
                    self.word("as")?;
                    self.word("the")?;
                    args.push((self.name("a parameter name")?, values));
                    if !self.eat_word("and") {
                        break;
                    }
                }
                self.punct(Tok::Comma)?;
            }
            self.word("it")?;
            refused |= self.eat_word("refuses");
            if !refused {
                self.word("gives")?;
                gives = Some(self.factor()?);
            }
        }
        Ok(ExampleDecl {
            text,
            args,
            gives,
            refused,
            description: self.description(),
        })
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
}
