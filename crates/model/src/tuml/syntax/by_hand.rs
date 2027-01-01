//! The hand-written reader of a patch's head and operations (before step
//! 56b), kept for the tests only: the oracle that the parser compiled from
//! `model/grammar/patch.print.ebnf` is compared with, on every patch of
//! the repository and on malformed ones ([`back_to_back`]). The
//! declarations, names and items inside are the model parser's, shared by
//! both. It resumes after an error at the words the grammar's operations
//! begin with, as the compiled parser does.

use super::{Decl, Document, Error, Expected, Op, Parser, Patch, Tok, Token, is_upper};
use crate::tuml::lexer;

mod back_to_back;
mod declarations;
mod elements;
mod models;
mod scenarios;

/// Reads a model by hand.
pub(crate) fn parse_model(tokens: &[Token]) -> Result<Document, Error> {
    Parser::new(tokens, false).document()
}

/// Reads a model by hand, recovering after an error in a declaration.
pub(crate) fn parse_model_recovering(tokens: &[Token]) -> (Option<Document>, Vec<Error>) {
    let mut p = Parser::new(tokens, true);
    match p.document() {
        Ok(doc) => (Some(doc), p.errors),
        Err(e) => {
            p.errors.push(e);
            (None, p.errors)
        }
    }
}

/// What the hand-written reader of models tried at the end of `tokens`.
pub(crate) fn expected_at_end_by_hand(tokens: &[Token]) -> Vec<Expected> {
    let mut p = Parser::new(tokens, true);
    let _ = p.document();
    p.tried(tokens.len() - 1)
}

/// Reads a patch by hand.
pub(crate) fn parse(tokens: &[Token]) -> Result<Patch, Error> {
    Parser::new(tokens, false).patch()
}

/// Reads a text by hand.
pub(crate) fn read(text: &str) -> Result<Patch, Error> {
    parse(&lexer::tokenize_in(text, true)?)
}

/// Reads a patch by hand, recovering after an error in an operation.
pub(crate) fn parse_recovering(tokens: &[Token]) -> (Option<Patch>, Vec<Error>) {
    let mut p = Parser::new(tokens, true);
    match p.patch() {
        Ok(patch) => (Some(patch), p.errors),
        Err(e) => {
            p.errors.push(e);
            (None, p.errors)
        }
    }
}

/// What the hand-written reader tried at the end of `tokens`.
pub(crate) fn expected_at_end(tokens: &[Token]) -> Vec<Expected> {
    let mut p = Parser::new(tokens, false);
    let _ = p.patch();
    p.tried(tokens.len() - 1)
}

impl Parser<'_> {
    /// Skip to the next patch operation: a word an operation begins with at the
    /// start of a line, after the one that failed (which began at `begin`).
    fn skip_operation(&mut self, begin: usize) {
        while *self.peek() != Tok::Eof {
            let t = &self.tokens[self.i];
            if self.i > begin
                && t.pos.column == 1
                && matches!(&t.tok, Tok::Word(w) if ["Add", "Replace", "Change", "Use", "Move", "Written", "Remove"].contains(&w.as_str()))
            {
                break;
            }
            self.bump();
        }
    }

    fn patch(&mut self) -> Result<Patch, Error> {
        self.word("Patch")?;
        self.word("for")?;
        let model = self.upper("a model name")?;
        self.punct(Tok::Comma)?;
        self.word("version")?;
        let version = self.version(&model)?;
        self.punct(Tok::Period)?;
        let description = self.description();
        let mut ops = Vec::new();
        loop {
            let begin = self.i;
            match self.operation() {
                Ok(op) => ops.push(op),
                Err(e) if self.recover => {
                    self.errors.push(e);
                    self.skip_operation(begin);
                    self.mark_skipped(begin);
                }
                Err(e) => return Err(e),
            }
            if self.at(&Tok::Eof) {
                break;
            }
        }
        Ok(Patch {
            model,
            version,
            description,
            ops,
        })
    }

    fn declarations(&mut self) -> Result<Vec<Decl>, Error> {
        self.punct(Tok::Colon)?;
        let mut decls = vec![self.declaration_in(false)?];
        while self.starts_declaration() {
            decls.push(self.declaration_in(false)?);
        }
        Ok(decls)
    }

    fn operation(&mut self) -> Result<Op, Error> {
        if self.eat_word("Add") {
            return Ok(Op::Add(self.declarations()?));
        }
        if self.eat_word("Replace") {
            return Ok(Op::Replace(self.declarations()?));
        }
        if self.is_word("Change") {
            let pos = self.pos();
            self.bump();
            let decls = self.declarations()?;
            if !decls.iter().all(|d| matches!(d, Decl::Instance(_))) {
                return Err(Error::at(
                    pos,
                    "\"Change:\" sets values of instances; use \"Replace:\" for other elements",
                ));
            }
            return Ok(Op::Change(decls));
        }
        if self.eat_word("Use") {
            let mut names = vec![self.upper("a model name")?];
            while self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
                names.push(self.upper("a model name")?);
            }
            self.punct(Tok::Period)?;
            return Ok(Op::Use(names));
        }
        if self.eat_word("Move") {
            let mut names = vec![self.upper("the name of a class, enumeration or association")?];
            while self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
                names.push(self.upper("the name of a class, enumeration or association")?);
            }
            self.word("to")?;
            let to = self.upper("a model name")?;
            self.punct(Tok::Period)?;
            let description = self.description();
            return Ok(Op::Move {
                names,
                to,
                description,
            });
        }
        if self.eat_word("Written") {
            self.word("against")?;
            if self.at(&Tok::Colon) {
                return Ok(Op::Original(self.declarations()?));
            }
            if !self.is_word("nothing") {
                return self.error("\":\" or \"nothing\"");
            }
            self.bump();
            self.word("it")?;
            self.word("names")?;
            self.punct(Tok::Period)?;
            return Ok(Op::Original(Vec::new()));
        }
        if !self.eat_word("Remove") {
            return self.error(
                "\"Add:\", \"Replace:\", \"Change:\", \"Use\", \"Move\", \"Written\" or \"Remove\"",
            );
        }
        if self.eat_word("operation") {
            let name = self.name("an operation name")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveOperation(name));
        }
        if self.eat_word("query") {
            let name = self.name("a query name")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveQuery(name));
        }
        if self.eat_word("requirement") {
            let pos = self.pos();
            let name = self.requirement_name()?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveRequirement(name, pos));
        }
        if self.eat_word("scenario") {
            let (name, pos) = self.scenario_name()?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveScenario(name, pos));
        }
        if self.eat_word("examples") {
            self.word("of")?;
            let of = self.examples_of()?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveExamples(of));
        }
        if !self.eat_word("from") {
            let name = self.upper("the name of a class, enumeration or association")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveElement(name));
        }
        if self.eat_word("state") {
            self.word("machine")?;
            let machine = self.upper("a state machine name")?;
            self.word("for")?;
            self.lower_article()?;
            let context = self.upper("a type name")?;
            self.punct(Tok::Colon)?;
            let mut items = Vec::new();
            loop {
                self.punct(Tok::Dash)?;
                items.push(self.machine_item()?);
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
            return Ok(Op::RemoveFromMachine {
                machine,
                context,
                items,
            });
        }
        // `Remove from Courtyard:`: values of an instance, named without
        // an article.
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            let instance = self.upper("the name of an instance")?;
            self.punct(Tok::Colon)?;
            let mut slots = Vec::new();
            loop {
                self.punct(Tok::Dash)?;
                slots.push(self.name("an attribute or the end of an association")?);
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
            return Ok(Op::RemoveFromInstance { instance, slots });
        }
        self.lower_article()?;
        let ty = self.upper("a type name")?;
        self.punct(Tok::Colon)?;
        let mut items = Vec::new();
        loop {
            self.punct(Tok::Dash)?;
            items.push(self.type_item()?);
            if !self.at(&Tok::Dash) {
                break;
            }
        }
        Ok(Op::RemoveFromType { ty, items })
    }
}
