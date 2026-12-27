//! The hand-written reader of a transformation's head, derived attributes,
//! refusals and mappings (before step 56b), kept for the tests only: the
//! oracle that the parser compiled from
//! `model/grammar/transformation.print.ebnf` is compared with, on every
//! transformation of the repository and on broken ones ([`back_to_back`]).
//! The values and conditions inside are the transformation parser's,
//! shared by both.

use super::{Parser, variable};
use crate::transformation::{Derived, Item, Mapping, Refusal, Source, Transformation};
use crate::tuml::Error;
use crate::tuml::lexer::{Tok, Token};

mod back_to_back;

/// Reads a transformation by hand.
pub(super) fn parse(tokens: &[Token]) -> Result<Transformation, Error> {
    Parser::new(tokens).transformation()
}

impl Parser<'_> {
    fn transformation(&mut self) -> Result<Transformation, Error> {
        self.word("Transformation")?;
        let name = self.upper()?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("version")?;
        let version = self.number()?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("from")?;
        let mut sources = vec![self.upper()?];
        while self.is_word("and") {
            self.next();
            sources.push(self.upper()?);
        }
        let mut target = None;
        if self.is_word("to") {
            self.next();
            target = Some(self.upper()?);
        }
        let mut uses = Vec::new();
        if self.is_word("using") {
            self.next();
            uses.push(self.upper()?);
            while self.is_word("and") {
                self.next();
                uses.push(self.upper()?);
            }
        }
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        let mut t = Transformation {
            name,
            version,
            sources,
            target,
            uses,
            description,
            derived: Vec::new(),
            mappings: Vec::new(),
            refusals: Vec::new(),
        };
        loop {
            if self.is_word("The") {
                t.derived.push(self.derived()?);
            } else if self.is_word("Refuse") {
                t.refusals.push(self.refusal()?);
            } else if self.is_word("Make") {
                t.mappings.push(self.mapping()?);
            } else if *self.peek() == Tok::Eof {
                return Ok(t);
            } else {
                return self.fail("\"The\", \"Refuse\", \"Make\" or the end of the text");
            }
        }
    }

    /// `Refuse an Attribute [of M] [at TERM] if CONDITION: MESSAGE.`
    fn refusal(&mut self) -> Result<Refusal, Error> {
        self.word("Refuse")?;
        self.article()?;
        let class = self.upper()?;
        let model = if self.is_word("of") {
            self.next();
            Some(self.upper()?)
        } else {
            None
        };
        let element = if self.is_word("at") {
            self.next();
            Some(self.primary()?)
        } else {
            None
        };
        self.word("if")?;
        let condition = self.condition()?;
        self.tok(Tok::Colon, "\":\" and the reason")?;
        let message = self.term()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        Ok(Refusal {
            class,
            model,
            element,
            condition,
            message,
            description,
        })
    }

    /// `The moves of an Event [of M] are TERM.`
    fn derived(&mut self) -> Result<Derived, Error> {
        self.word("The")?;
        let name = self.name()?;
        self.word("of")?;
        self.article()?;
        let class = self.upper()?;
        // `of Procedure`: when an earlier source has a class of that name.
        let model = if self.is_word("of") {
            self.next();
            Some(self.upper()?)
        } else {
            None
        };
        let many = if self.is_word("are") {
            self.next();
            true
        } else {
            self.word("is")?;
            false
        };
        let value = self.term()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        Ok(Derived {
            name,
            class,
            model,
            many,
            value,
            description,
        })
    }

    /// `Make a Branch from a Transition [and a ...]:` then items.
    fn mapping(&mut self) -> Result<Mapping, Error> {
        self.word("Make")?;
        self.article()?;
        let made = self.upper()?;
        let label = self.label()?;
        self.word("from")?;
        let mut sources = Vec::new();
        loop {
            self.article()?;
            let class = self.upper()?;
            let model = if self.is_word("of") {
                self.next();
                Some(self.upper()?)
            } else {
                None
            };
            // `a Class (the owner)`: a name for the source.
            let variable = if *self.peek() == Tok::LParen {
                self.next();
                self.word("the")?;
                let name = self.name()?;
                self.tok(Tok::RParen, "\")\"")?;
                name
            } else {
                variable(&class)
            };
            sources.push(Source {
                variable,
                class,
                model,
            });
            if self.is_word("and") {
                self.next();
            } else {
                break;
            }
        }
        // `… when the value of the int lit is less than 0`: the mapping
        // applies only when this holds.
        let condition = if self.is_word("when") {
            self.next();
            Some(self.condition()?)
        } else {
            None
        };
        // `Make a ThisExpression from an AttrRef.`: a class with no
        // attributes is made with no items.
        if *self.peek() == Tok::Period {
            self.next();
            return Ok(Mapping {
                made,
                label,
                sources,
                condition,
                items: Vec::new(),
                description: self.description(),
            });
        }
        self.tok(
            Tok::Colon,
            "\":\" (or \".\" when the made class has no attributes)",
        )?;
        let description = self.description();
        let mut items = Vec::new();
        while *self.peek() == Tok::Dash {
            self.next();
            let field = self.name()?;
            self.tok(Tok::Colon, "\":\"")?;
            let value = self.term()?;
            let description = self.description();
            items.push(Item {
                field,
                value,
                description,
            });
        }
        if items.is_empty() {
            return self.fail("\"-\" and an attribute of the made class");
        }
        Ok(Mapping {
            made,
            label,
            sources,
            condition,
            items,
            description,
        })
    }
}
