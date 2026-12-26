//! Requirements and their traces, queries and operations.

use super::formats::Bounds;
use super::*;

impl<'t> Parser<'t> {
    /// The name of a requirement in quotes: words of letters, digits and
    /// hyphens separated by single spaces (`"SRS-12 never overdose"`).
    pub(super) fn requirement_name(&mut self) -> Result<String, Error> {
        let pos = self.pos();
        let name = match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                s
            }
            _ => return self.error("the requirement name in quotes"),
        };
        let ok = !name.is_empty()
            && name.split(' ').all(|w| {
                w.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !ok {
            return Err(Error::at(
                pos,
                "a requirement name is words of letters, digits and hyphens separated by single spaces",
            ));
        }
        Ok(name)
    }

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
            self.probe(self.i, Expected::Word("for".into()));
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

    pub(super) fn trace_item(&mut self) -> Result<TraceItem, Error> {
        if self.eat_word("Rule") {
            let pos = self.pos();
            return match self.peek().clone() {
                Tok::Str(s) => {
                    self.bump();
                    Ok(TraceItem::Rule(s, pos))
                }
                _ => self.error("the rule name in quotes"),
            };
        }
        if self.is_word("State") && self.is_word_at(1, "machine") {
            self.bump();
            self.bump();
            return Ok(TraceItem::StateMachine(self.upper("a state machine name")?));
        }
        if self.eat_word("state") {
            return Ok(TraceItem::State(self.upper("a state name")?));
        }
        if self.is_word("on") || self.is_word("after") {
            let pos = self.pos();
            let (event, after) = self.trigger()?;
            self.punct(Tok::Comma)?;
            let source = self.upper("a state name")?;
            self.word("becomes")?;
            let target = self.upper("a state name")?;
            return Ok(TraceItem::Transition {
                event,
                after,
                source,
                target,
                pos,
            });
        }
        if self.eat_word("operation") {
            return Ok(TraceItem::Operation(self.name("an operation name")?));
        }
        if self.eat_word("query") {
            return Ok(TraceItem::Query(self.name("a query name")?));
        }
        if self.eat_word("the") {
            return Ok(TraceItem::Attribute(self.name("an attribute name")?));
        }
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            return Ok(TraceItem::Element(
                self.upper("a class, enumeration or association")?,
            ));
        }
        self.error(
            "an element that meets the requirement (a class, \"the\" attribute, \"Rule\", \"State machine\", \"state\", \"on\" event, \"operation\" or \"query\")",
        )
    }

    /// Lowercase words up to `of` (not included): a name in a query's result.
    pub(super) fn name_before_of(&mut self, what: &str) -> Result<Name, Error> {
        self.probe(self.i, Expected::Name(what.to_string()));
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
                self.probe(self.i, Expected::Word("for".into()));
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
    fn pages(&mut self) -> Result<i64, Error> {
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

    /// Whether `the NAME is a Kind` comes next.
    fn kind_test_ahead(&self) -> bool {
        if !self.is_word("the") {
            return false;
        }
        let mut k = 1;
        while matches!(self.peek_at(k), Tok::Word(w) if is_name_word(w) && w != "is") {
            k += 1;
        }
        k > 1
            && self.is_word_at(k, "is")
            && (self.is_word_at(k + 1, "a") || self.is_word_at(k + 1, "an"))
            && matches!(self.peek_at(k + 2), Tok::Word(w) if is_upper(w))
    }

    /// The type of a parameter or result: `[list of at most N] TYPE [of at
    /// most N characters] [from MIN to MAX]`; lists only where `list`.
    pub(super) fn param_type(&mut self, name: Name, list: bool) -> Result<ParamDecl, Error> {
        let (fewest, capacity) = if list && self.is_word("list") {
            self.bump();
            self.word("of")?;
            self.list_bounds(true)?
        } else {
            (None, None)
        };
        let (ty, kind) = self.type_or_kind()?;
        let (length, format) = if ty.text == "text" {
            (self.text_length()?, self.written_as()?)
        } else {
            (
                Bounds {
                    least: None,
                    most: None,
                },
                None,
            )
        };
        let unit = self.measure_unit(&ty)?;
        let decimals = if unit.is_some() {
            self.decimals()?
        } else {
            None
        };
        let range = self.range_with(decimals.unwrap_or(0), ty.text == "decimal")?;
        let mark = if self.at_mark() {
            self.bump();
            self.mark()?
        } else {
            None
        };
        Ok(ParamDecl {
            kind,
            mark,
            name,
            ty,
            range,
            length: length.most,
            min_length: length.least,
            format,
            fewest,
            capacity,
            unit,
            decimals,
        })
    }
}
