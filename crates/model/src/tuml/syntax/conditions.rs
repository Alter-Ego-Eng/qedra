//! Conditions: comparisons, quantifiers over lists, `and`/`or` lists
//! (grammar module `conditions`).

use super::*;

impl<'t> Parser<'t> {
    pub(super) fn condition(&mut self) -> Result<Expr, Error> {
        let mut e = self.clause()?;
        let connector = if self.is_word("and") {
            Some(("and", BinOp::And, "or"))
        } else if self.is_word("or") {
            Some(("or", BinOp::Or, "and"))
        } else {
            None
        };
        if let Some((word, op, other)) = connector {
            while self.eat_word(word) {
                let rhs = self.clause()?;
                e = Expr::Binary(op, Box::new(e), Box::new(rhs));
            }
            if self.is_word(other) {
                return Err(Error::at(
                    self.pos(),
                    "\"and\" and \"or\" cannot be mixed without parentheses: group the parts with ( )",
                ));
            }
        }
        Ok(e)
    }

    /// The name of a quantifier's element: the words before `of`.
    /// `word w of TEXT` after `for each` or `there is a`: one word names
    /// the word, as `character c` does (step 28c).
    fn at_word_of_text(&self) -> bool {
        self.is_word("word")
            && matches!(self.peek_at(1), Tok::Word(w) if w != "of" && is_name_word(w))
            && self.is_word_at(2, "of")
    }

    fn word_of_text(&mut self) -> Result<(Name, Expr), Error> {
        self.word("word")?;
        let var = self.element_name()?;
        self.word("of")?;
        Ok((var, self.value()?))
    }

    pub(super) fn element_name(&mut self) -> Result<Name, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            if w == "of" || !is_name_word(&w) || (w == "that" && !words.is_empty()) {
                break;
            }
            self.bump();
            words.push(w);
        }
        if words.is_empty() {
            self.probe(self.i, Expected::Name("an element name".into()));
            return self.error("an element name");
        }
        Ok(Name { words, pos })
    }

    /// `the ends of the association`: a list name that ends in `of`, then
    /// the object whose list it is.
    pub(super) fn list_object(&mut self, list: &mut Name) -> Result<Option<Expr>, Error> {
        if list.words.len() > 1
            && list.words.last().is_some_and(|w| w == "of")
            && self.is_word("the")
        {
            list.words.pop();
            return Ok(Some(self.factor()?));
        }
        Ok(None)
    }

    /// `of the LIST` after a quantified element, or nothing: then the list
    /// is the one whose elements are of the class the element names, found
    /// when names are resolved (`for each state, …`, step 29e).
    pub(super) fn quantified_list(&mut self, var: &Name) -> Result<(Name, Option<Expr>), Error> {
        if !self.eat_word("of") {
            let list = Name {
                words: Vec::new(),
                pos: var.pos,
            };
            return Ok((list, None));
        }
        self.word("the")?;
        let mut list = self.name("a list attribute name")?;
        let object = self.list_object(&mut list)?;
        Ok((list, object))
    }

    /// `that the house stands on` or `that contains the space`, after an
    /// object's name: a relative clause with a declared verb.
    pub(super) fn relative(&mut self) -> Result<Rel, Error> {
        self.word("that")?;
        if self.eat_word("the") {
            let pos = self.pos();
            let mut words = Vec::new();
            while let Tok::Word(w) = self.peek().clone() {
                if AFTER_VALUE.contains(&w.as_str()) || is_upper(&w) {
                    break;
                }
                self.bump();
                words.push(w);
            }
            if words.len() < 2 {
                return Err(Error::at(
                    pos,
                    "expected a name and a declared verb (\"that the house contains\")",
                ));
            }
            return Ok(Rel::Object(words, pos));
        }
        let pos = self.pos();
        // `that is contained by the house`, `that are placed by the
        // customer` (step 37h).
        if (self.is_word("is") || self.is_word("are"))
            && matches!(self.peek_at(1), Tok::Word(w) if w != "the" && !is_upper(w))
        {
            self.bump();
            let mut verb = Vec::new();
            while let Tok::Word(w) = self.peek().clone() {
                if w == "by" || AFTER_VALUE.contains(&w.as_str()) || is_upper(&w) {
                    break;
                }
                self.bump();
                verb.push(w);
            }
            if verb.is_empty() {
                return Err(Error::at(
                    pos,
                    "expected a declared verb in the passive (\"that is contained by the house\")",
                ));
            }
            self.word("by")?;
            self.word("the")?;
            let subject = self.name("the name of an end of the association")?;
            return Ok(Rel::Passive(verb, subject));
        }
        let mut verb = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            if AFTER_VALUE.contains(&w.as_str()) || is_upper(&w) {
                break;
            }
            self.bump();
            verb.push(w);
        }
        if verb.is_empty() {
            return Err(Error::at(
                pos,
                "expected a declared verb (\"that contains the space\", \"that the house contains\")",
            ));
        }
        self.word("the")?;
        let object = self.name("the name of an end of the association")?;
        Ok(Rel::Subject(verb, object))
    }

    /// `no two states [such that …] have the same name [and the same name
    /// of the event]`: no two elements of a list share their keys (31a).
    pub(super) fn distinct(&mut self) -> Result<Expr, Error> {
        self.word("no")?;
        self.word("two")?;
        let list = self.element_name()?;
        let filter = if self.eat_word("such") {
            self.word("that")?;
            Some(Box::new(self.condition()?))
        } else {
            None
        };
        self.word("have")?;
        let mut keys = Vec::new();
        loop {
            self.word("the")?;
            self.word("same")?;
            // `name of the event`: the name, then the objects it is read
            // through, innermost last.
            let mut path = vec![self.element_name()?];
            while self.is_word("of") && self.is_word_at(1, "the") {
                self.bump();
                self.bump();
                path.push(self.element_name()?);
            }
            keys.push(path);
            if !(self.is_word("and") && self.is_word_at(1, "the") && self.is_word_at(2, "same")) {
                break;
            }
            self.bump();
        }
        Ok(Expr::Distinct(list, filter, keys))
    }

    pub(super) fn clause(&mut self) -> Result<Expr, Error> {
        if self.is_word("no") && self.is_word_at(1, "two") {
            return self.distinct();
        }
        if self.is_word("there") && self.is_word_at(1, "is") {
            self.bump();
            self.bump();
            // `there is no state such that …` (step 29e).
            let none = self.eat_word("no");
            if !none {
                self.lower_article()?;
            }
            if self.at_word_of_text() {
                let (var, text) = self.word_of_text()?;
                self.word("such")?;
                self.word("that")?;
                let e = Expr::EachWord(false, var, Box::new(text), Box::new(self.condition()?));
                return Ok(if none { Expr::Not(Box::new(e)) } else { e });
            }
            let var = self.element_name()?;
            if self.is_word("that") {
                let rel = self.relative()?;
                self.word("such")?;
                self.word("that")?;
                let e = Expr::Each(false, var, rel, Box::new(self.condition()?));
                return Ok(if none { Expr::Not(Box::new(e)) } else { e });
            }
            let (list, object) = self.quantified_list(&var)?;
            self.word("such")?;
            self.word("that")?;
            let body = self.condition()?;
            let e = match object {
                Some(o) => Expr::ElementsOf(false, var, list, Box::new(o), Box::new(body)),
                None => Expr::Exists(var, list, Box::new(body)),
            };
            return Ok(if none { Expr::Not(Box::new(e)) } else { e });
        }
        if self.is_word("for") && self.is_word_at(1, "each") {
            self.bump();
            self.bump();
            if self.at_word_of_text() {
                let (var, text) = self.word_of_text()?;
                self.punct(Tok::Comma)?;
                let body = self.condition()?;
                return Ok(Expr::EachWord(true, var, Box::new(text), Box::new(body)));
            }
            let var = self.element_name()?;
            // `for each span and the next span of the spans, …` (step 28c).
            if self.is_word("and") && self.is_word_at(1, "the") && self.is_word_at(2, "next") {
                self.bump();
                self.bump();
                let pos = self.pos();
                self.bump();
                let mut next = self.element_name()?;
                next.words.insert(0, "next".into());
                next.pos = pos;
                let (list, object) = self.quantified_list(&var)?;
                if object.is_some() {
                    return self.error("a list of the object itself after \"of the\"");
                }
                self.punct(Tok::Comma)?;
                let body = self.condition()?;
                return Ok(Expr::Consecutive(var, next, list, Box::new(body)));
            }
            if self.is_word("that") {
                let rel = self.relative()?;
                self.punct(Tok::Comma)?;
                return Ok(Expr::Each(true, var, rel, Box::new(self.condition()?)));
            }
            let (list, object) = self.quantified_list(&var)?;
            self.punct(Tok::Comma)?;
            let body = self.condition()?;
            return Ok(match object {
                Some(o) => Expr::ElementsOf(true, var, list, Box::new(o), Box::new(body)),
                None => Expr::ForAll(var, list, Box::new(body)),
            });
        }
        if self.eat_word("not") {
            self.punct(Tok::LParen)?;
            let e = self.condition()?;
            self.punct(Tok::RParen)?;
            return Ok(Expr::Not(Box::new(e)));
        }
        if self.at(&Tok::LParen) && !self.paren_group_is_value() {
            self.bump();
            let e = self.condition()?;
            self.punct(Tok::RParen)?;
            return Ok(e);
        }
        self.comparison()
    }

    /// Bounded scan: a "(" starts a value when the word after its matching ")"
    /// continues a value or a comparison ("is", "plus", "minus", "times"), as in
    /// "(the a plus the b) times 2 is at least 3". Otherwise it groups a condition.
    pub(super) fn paren_group_is_value(&self) -> bool {
        let mut depth = 0usize;
        let mut k = 0usize;
        loop {
            match self.peek_at(k) {
                Tok::LParen => depth += 1,
                Tok::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return ["is", "plus", "minus", "times"]
                            .iter()
                            .any(|w| self.is_word_at(k + 1, w));
                    }
                }
                Tok::Eof => return false,
                _ => {}
            }
            k += 1;
        }
    }

    pub(super) fn comparison(&mut self) -> Result<Expr, Error> {
        let lhs = self.value()?;
        self.comparison_tail(lhs)
    }

    /// What follows the value a comparison is about.
    pub(super) fn comparison_tail(&mut self, lhs: Expr) -> Result<Expr, Error> {
        // `… are distinct` (step 28c): the only use of "are" in conditions.
        if self.eat_word("are") {
            self.word("distinct")?;
            return Ok(Expr::AreDistinct(Box::new(lhs)));
        }
        if self.eat_word("contains") {
            let rhs = self.value()?;
            return Ok(Expr::Contains(Box::new(lhs), Box::new(rhs)));
        }
        if self.eat_word("starts") {
            self.word("with")?;
            self.lower_article()?;
            if self.eat_word("digit") {
                return Ok(Expr::TextTest(
                    Box::new(lhs),
                    crate::ir::TextShape::DigitFirst,
                ));
            }
            let shape = if self.eat_word("capital") {
                crate::ir::TextShape::CapitalFirst
            } else if self.eat_word("lowercase") {
                crate::ir::TextShape::LowercaseFirst
            } else {
                return self.error("\"capital\", \"lowercase\" or \"digit\"");
            };
            self.word("letter")?;
            return Ok(Expr::TextTest(Box::new(lhs), shape));
        }
        if self.eat_word("has") {
            self.word("only")?;
            self.word("letters")?;
            self.word("and")?;
            self.word("digits")?;
            return Ok(Expr::TextTest(
                Box::new(lhs),
                crate::ir::TextShape::LettersAndDigits,
            ));
        }
        self.word("is")?;
        // `is a ListedElevation`: a kind test (step 58).
        if (self.is_word("a") || self.is_word("an"))
            && matches!(self.peek_at(1), Tok::Word(w) if is_upper(w))
        {
            self.bump();
            let kind = self.upper("a kind of object")?;
            return Ok(Expr::KindTest(Box::new(lhs), kind));
        }
        if self.eat_word("present") {
            return Ok(Expr::Presence(Box::new(lhs), true));
        }
        if self.eat_word("absent") {
            return Ok(Expr::Presence(Box::new(lhs), false));
        }
        if self.eat_word("reachable") {
            self.word("from")?;
            let origin = self.value()?;
            self.word("through")?;
            self.word("the")?;
            let mut edges = self.name("a list attribute name")?;
            // `the transitions from the source`: the list's name ends before
            // `from`.
            if edges.words.len() > 1 && edges.words.last().is_some_and(|w| w == "from") {
                edges.words.pop();
            } else {
                self.word("from")?;
            }
            self.word("the")?;
            let source = self.name("the attribute an edge starts from")?;
            self.word("to")?;
            self.word("the")?;
            let target = self.name("the attribute an edge leads to")?;
            return Ok(Expr::Reachable(
                Box::new(lhs),
                Box::new(origin),
                edges,
                source,
                target,
            ));
        }
        // Compact comparisons (step 29e), read as the comparisons they stand
        // for: `is between 1 and 10`, `is one of Open, Closed`, and their
        // negations.
        let negated = self.is_word("not")
            && ["between", "one", "positive", "empty"]
                .iter()
                .any(|w| self.is_word_at(1, w));
        if negated {
            self.bump();
        }
        // `is positive`: greater than 0 (`is not positive`: at most 0).
        if self.eat_word("positive") {
            let zero = Expr::Number("0".to_string(), self.pos());
            let op = if negated { BinOp::Le } else { BinOp::Gt };
            return Ok(Expr::Binary(op, Box::new(lhs), Box::new(zero)));
        }
        // `is empty`: a list without elements, or a text without characters.
        if self.eat_word("empty") {
            return Ok(Expr::Empty(Box::new(lhs), !negated));
        }
        if self.eat_word("between") {
            let low = self.value()?;
            self.word("and")?;
            let high = self.value()?;
            let (a, b, join) = if negated {
                (BinOp::Lt, BinOp::Gt, BinOp::Or)
            } else {
                (BinOp::Ge, BinOp::Le, BinOp::And)
            };
            return Ok(Expr::Binary(
                join,
                Box::new(Expr::Binary(a, Box::new(lhs.clone()), Box::new(low))),
                Box::new(Expr::Binary(b, Box::new(lhs), Box::new(high))),
            ));
        }
        if self.eat_word("one") {
            self.word("of")?;
            let (op, join) = if negated {
                (BinOp::Ne, BinOp::And)
            } else {
                (BinOp::Eq, BinOp::Or)
            };
            let first = self.value()?;
            // One value read from the object (`the ids of the classes of the
            // source followed by …`): equal to it, or one of the values it
            // collects, as the resolver finds (step 28c).
            let listed = self.peek() == &Tok::Comma
                && match self.peek_at(1) {
                    Tok::Number(_) | Tok::Str(_) => true,
                    Tok::Word(w) => {
                        w.chars().next().is_some_and(char::is_uppercase)
                            || w == "true"
                            || w == "false"
                    }
                    _ => false,
                };
            if !listed && matches!(first, Expr::The(_) | Expr::Member(..) | Expr::Concat(..)) {
                return Ok(Expr::IsOneOf(Box::new(lhs), Box::new(first), negated));
            }
            let mut e = Expr::Binary(op, Box::new(lhs.clone()), Box::new(first));
            // More values follow a comma when the next word is a value
            // written as is (`Closed`, `5`, `"x"`, `true`): `if the mode is one
            // of Idle, Off, then …` ends before `then`.
            while self.peek() == &Tok::Comma
                && match self.peek_at(1) {
                    Tok::Number(_) | Tok::Str(_) => true,
                    Tok::Word(w) => {
                        w.chars().next().is_some_and(char::is_uppercase)
                            || w == "true"
                            || w == "false"
                    }
                    _ => false,
                }
            {
                self.bump();
                let next = Expr::Binary(op, Box::new(lhs.clone()), Box::new(self.value()?));
                e = Expr::Binary(join, Box::new(e), Box::new(next));
            }
            return Ok(e);
        }
        let op = if self.eat_word("equal") {
            self.word("to")?;
            BinOp::Eq
        } else if self.eat_word("not") {
            self.word("equal")?;
            self.word("to")?;
            BinOp::Ne
        } else if self.eat_word("greater") {
            self.word("than")?;
            BinOp::Gt
        } else if self.eat_word("less") {
            self.word("than")?;
            BinOp::Lt
        } else if self.eat_word("before") {
            BinOp::Before
        } else if self.eat_word("after") {
            BinOp::After
        } else if self.eat_word("at") {
            if self.eat_word("least") {
                BinOp::Ge
            } else if self.eat_word("most") {
                BinOp::Le
            } else {
                return self.error("\"least\" or \"most\"");
            }
        } else {
            return self.error(
                "a comparison (\"equal to\", \"not equal to\", \"greater than\", \"less than\", \"at least\", \"at most\", \"before\", \"after\")",
            );
        };
        let rhs = self.value()?;
        Ok(Expr::Binary(op, Box::new(lhs), Box::new(rhs)))
    }
}
