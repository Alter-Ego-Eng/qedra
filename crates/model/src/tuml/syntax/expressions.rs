//! Conditions and values: comparisons, quantifiers over lists, arithmetic,
//! conditional values (`(A if C, otherwise B)`).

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
                "a comparison (\"equal to\", \"not equal to\", \"greater than\", \"less than\", \"at least\", \"at most\")",
            );
        };
        let rhs = self.value()?;
        Ok(Expr::Binary(op, Box::new(lhs), Box::new(rhs)))
    }

    // ---- values -----------------------------------------------------------

    pub(super) fn value(&mut self) -> Result<Expr, Error> {
        let mut e = self.term()?;
        loop {
            if matches!(self.peek(), Tok::Word(w) if w == "followed")
                && matches!(self.peek_at(1), Tok::Word(b) if b == "by")
            {
                self.bump();
                self.bump();
                let rhs = self.term()?;
                e = Expr::Concat(Box::new(e), Box::new(rhs));
                continue;
            }
            let op = if self.eat_word("plus") {
                BinOp::Plus
            } else if self.eat_word("minus") {
                BinOp::Minus
            } else {
                return Ok(e);
            };
            let rhs = self.term()?;
            e = Expr::Binary(op, Box::new(e), Box::new(rhs));
        }
    }

    pub(super) fn term(&mut self) -> Result<Expr, Error> {
        let mut e = self.power()?;
        while self.eat_word("times") {
            let rhs = self.factor()?;
            e = Expr::Binary(BinOp::Times, Box::new(e), Box::new(rhs));
        }
        Ok(e)
    }

    /// `2 to the power of the bits` (step 28c): binds tighter than
    /// `times`; the exponent is one factor.
    fn power(&mut self) -> Result<Expr, Error> {
        let pos = self.pos();
        let base = self.factor()?;
        if self.is_word("to") && self.is_word_at(1, "the") && self.is_word_at(2, "power") {
            self.bump();
            self.bump();
            self.bump();
            self.word("of")?;
            let exponent = self.factor()?;
            return self.conversion(Expr::Power(Box::new(base), Box::new(exponent), pos));
        }
        self.conversion(base)
    }

    /// `VALUE in UNIT` (`the width in millimetres`): the unit is the longest
    /// run of words that names one, so the words after it stay unread.
    fn conversion(&mut self, value: Expr) -> Result<Expr, Error> {
        self.probe(self.i, Expected::Word("in".into()));
        if !self.is_word("in") {
            return Ok(value);
        }
        self.bump();
        let pos = self.pos();
        let mut words = Vec::new();
        let mut k = 0;
        while let Tok::Word(w) = self.peek_at(k) {
            if is_upper(w) || words.len() == 8 {
                break;
            }
            words.push(w.clone());
            k += 1;
        }
        let Some(n) = crate::units::phrase_len(&words).filter(|n| *n > 0) else {
            let found = words.first().cloned().unwrap_or_default();
            let e = Error::at(
                pos,
                if found.is_empty() {
                    "a unit to convert to (millimetres, square metres)".to_string()
                } else {
                    format!("unknown unit \"{found}\"")
                },
            );
            return Err(if found.is_empty() {
                e
            } else {
                e.about(found, crate::units::names())
            });
        };
        for _ in 0..n {
            self.bump();
        }
        words.truncate(n);
        Ok(Expr::Convert(Box::new(value), UnitPhrase { words, pos }))
    }

    /// The unit written after a number (`1.8 square metres`), if the words
    /// that follow name one: the longest run that does.
    fn unit_after(&mut self) -> Option<UnitPhrase> {
        if crate::units::loading() || !matches!(self.peek(), Tok::Word(_)) {
            return None;
        }
        let pos = self.pos();
        let mut words = Vec::new();
        let mut k = 0;
        while let Tok::Word(w) = self.peek_at(k) {
            if is_upper(w) || words.len() == 8 {
                break;
            }
            words.push(w.clone());
            k += 1;
        }
        let n = crate::units::phrase_len(&words).filter(|n| *n > 0)?;
        for _ in 0..n {
            self.bump();
        }
        words.truncate(n);
        Some(UnitPhrase { words, pos })
    }

    pub(super) fn factor(&mut self) -> Result<Expr, Error> {
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Number(n) => {
                self.bump();
                match self.unit_after() {
                    Some(phrase) => Ok(Expr::Quantity(n, pos, phrase)),
                    None => Ok(Expr::Number(n, pos)),
                }
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr::Text(s))
            }
            Tok::LParen => {
                self.bump();
                self.probe(self.i, Expected::Word("starting".into()));
                if self.is_word("the")
                    && self.is_word_at(1, "sum")
                    && matches!(self.peek_at(2), Tok::Comma)
                {
                    let e = self.accumulate()?;
                    self.punct(Tok::RParen)?;
                    return Ok(e);
                }
                if self.is_word("the")
                    && self.is_word_at(1, "concatenation")
                    && matches!(self.peek_at(2), Tok::Comma)
                {
                    let e = self.spell()?;
                    self.punct(Tok::RParen)?;
                    return Ok(e);
                }
                if self.is_word("starting") && self.is_word_at(1, "at") {
                    let e = self.repeat()?;
                    self.punct(Tok::RParen)?;
                    return Ok(e);
                }
                let e = self.value()?;
                self.probe(self.i, Expected::Word("if".into()));
                let e = if self.is_word("if") { self.choice(e)? } else { e };
                self.punct(Tok::RParen)?;
                Ok(e)
            }
            Tok::Word(w) => match self.note_value_words(&w) {
                "true" | "false" => {
                    self.bump();
                    Ok(Expr::Bool(w == "true"))
                }
                "negative" => {
                    self.bump();
                    Ok(Expr::Negative(Box::new(self.factor()?)))
                }
                "its" => {
                    self.bump();
                    let name = self.name("an attribute name")?;
                    Ok(Expr::Its(name))
                }
                "the" => {
                    self.bump();
                    self.probe(self.i, Expected::Word("result".into()));
                    if self.is_word("result") && self.is_word_at(1, "of") {
                        self.bump();
                        self.bump();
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
                        return Ok(Expr::Invoke(operation, args));
                    }
                    // `the character AT of TEXT`, `the characters START to
                    // END of TEXT` (step 35e): a position follows, never
                    // `of`, so `the character of the player` stays a name.
                    if (self.is_word("character") || self.is_word("characters"))
                        && (matches!(self.peek_at(1), Tok::Number(_) | Tok::LParen)
                            || self.is_word_at(1, "the"))
                    {
                        let several = self.is_word("characters");
                        self.bump();
                        let start = self.position()?;
                        let end = if several {
                            self.word("to")?;
                            self.position()?
                        } else {
                            start.clone()
                        };
                        let text = self.factor()?;
                        return Ok(Expr::Slice(Box::new(text), Box::new(start), Box::new(end)));
                    }
                    if self.is_word("lowercase") && self.is_word_at(1, "of") {
                        self.bump();
                        self.bump();
                        return Ok(Expr::Lowercase(Box::new(self.factor()?)));
                    }
                    const AGGREGATES: [&str; 7] = [
                        "number", "sum", "largest", "smallest", "length", "first", "last",
                    ];
                    for w in AGGREGATES {
                        self.probe(self.i, Expected::Word(w.into()));
                    }
                    if self.is_word_at(1, "of") && AGGREGATES.iter().any(|w| self.is_word(w)) {
                        let what = self.bump().clone();
                        self.bump();
                        if matches!(&what.tok, Tok::Word(w) if w == "length") {
                            return Ok(Expr::Length(Box::new(self.factor()?)));
                        }
                        self.word("the")?;
                        let list = self.name("a list attribute name")?;
                        return Ok(match &what.tok {
                            Tok::Word(w) if w == "number" => Expr::Count(list),
                            Tok::Word(w) if w == "largest" => Expr::Extreme(true, list),
                            Tok::Word(w) if w == "smallest" => Expr::Extreme(false, list),
                            Tok::Word(w) if w == "first" => Expr::EndOf(true, list),
                            Tok::Word(w) if w == "last" => Expr::EndOf(false, list),
                            _ => Expr::Sum(list),
                        });
                    }
                    let mut name = self.name("an attribute or parameter name")?;
                    // `the source of the transition`: the name ends in `of`
                    // and an object follows.
                    if name.words.len() > 1
                        && name.words.last().is_some_and(|w| w == "of")
                        && self.is_word("the")
                    {
                        name.words.pop();
                        return Ok(Expr::Member(name, Box::new(self.factor()?)));
                    }
                    self.probe(self.i, Expected::Word("before".into()));
                    if self.eat_word("before") {
                        self.word("the")?;
                        self.word("event")?;
                        return Ok(Expr::Before(name));
                    }
                    if self.is_word("that") {
                        let rel = self.relative()?;
                        return Ok(Expr::Relative(name, rel));
                    }
                    Ok(Expr::The(name))
                }
                _ if is_upper(&w) => Ok(Expr::Upper(self.upper("an enumeration value")?)),
                _ => self.error("a value (a number, text in quotes, true, false, an enumeration value or \"the …\")"),
            },
            _ => {
                self.note_value_words("");
                self.error("a value (a number, text in quotes, true, false, an enumeration value or \"the …\")")
            }
        }
    }

    /// After `(VALUE`: `if CONDITION, VALUE if CONDITION, …, otherwise
    /// VALUE`, the cases in order (the first whose condition holds gives the
    /// value); the closing `)` is left to the caller.
    pub(super) fn choice(&mut self, chosen: Expr) -> Result<Expr, Error> {
        self.word("if")?;
        let condition = self.condition()?;
        if self.at(&Tok::RParen) {
            return Err(Error::at(
                self.pos(),
                "expected \", otherwise …\": a conditional value ends with the value it takes when no condition holds",
            ));
        }
        self.punct(Tok::Comma)?;
        self.probe(self.i, Expected::Word("otherwise".into()));
        let other = if self.eat_word("otherwise") {
            self.value()?
        } else {
            let next = self.value()?;
            self.choice(next)?
        };
        Ok(Expr::Choice(
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
        ))
    }

    /// After `(`: `the sum, for each VAR of the LIST, of VALUE`; the closing
    /// `)` is left to the caller.
    pub(super) fn accumulate(&mut self) -> Result<Expr, Error> {
        self.word("the")?;
        self.word("sum")?;
        self.punct(Tok::Comma)?;
        self.word("for")?;
        self.word("each")?;
        let var = self.element_name()?;
        let pos = self.pos();
        let (list, object) = self.quantified_list(&var)?;
        if object.is_some() || list.words.is_empty() {
            return Err(Error::at(
                pos,
                "a sum is over a list of the object: \"for each VALUE of the LIST\"",
            ));
        }
        self.punct(Tok::Comma)?;
        self.word("of")?;
        let value = self.value()?;
        Ok(Expr::Accumulate(var, list, Box::new(value)))
    }

    /// A position in a text, then `of` (step 35e): a whole number, a value
    /// in parentheses, or `the NAME`, whose name ends before `of`.
    pub(super) fn position(&mut self) -> Result<Expr, Error> {
        let e = if self.is_word("the") {
            self.bump();
            let mut name = self.name("a parameter or attribute name")?;
            if name.words.len() > 1 && name.words.last().is_some_and(|w| w == "of") {
                name.words.pop();
                return Ok(Expr::The(name));
            }
            Expr::The(name)
        } else {
            self.factor()?
        };
        if !self.is_word("to") {
            self.word("of")?;
        }
        Ok(e)
    }

    /// After `(`: `the concatenation, for each character VAR at position
    /// INDEX of TEXT, of VALUE`; the closing `)` is left to the caller.
    pub(super) fn spell(&mut self) -> Result<Expr, Error> {
        self.word("the")?;
        self.word("concatenation")?;
        self.punct(Tok::Comma)?;
        self.word("for")?;
        self.word("each")?;
        self.word("character")?;
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            if w == "at" || !is_name_word(&w) {
                break;
            }
            self.bump();
            words.push(w);
        }
        if words.is_empty() {
            return self.error("the name of the character");
        }
        let var = Name { words, pos };
        self.word("at")?;
        self.word("position")?;
        let index = self.element_name()?;
        self.word("of")?;
        let text = self.factor()?;
        self.punct(Tok::Comma)?;
        self.word("of")?;
        let value = self.value()?;
        Ok(Expr::Spell(var, index, Box::new(text), Box::new(value)))
    }

    /// After `(`: `starting at START, the VAR becomes STEP until CONDITION,
    /// at most N times`; the closing `)` is left to the caller.
    pub(super) fn repeat(&mut self) -> Result<Expr, Error> {
        self.word("starting")?;
        self.word("at")?;
        let start = self.value()?;
        self.punct(Tok::Comma)?;
        self.word("the")?;
        let var = self.name("the name of the value computed")?;
        self.word("becomes")?;
        let step = self.value()?;
        self.word("until")?;
        let until = self.condition()?;
        self.punct(Tok::Comma)?;
        self.word("at")?;
        self.word("most")?;
        let pos = self.pos();
        let rounds: i64 = match self.peek().clone() {
            Tok::Number(n) if !n.contains('.') => {
                self.bump();
                n.parse()
                    .map_err(|_| Error::at(pos, "this number of rounds is too large"))?
            }
            _ => return self.error("a whole number of rounds"),
        };
        self.word("times")?;
        Ok(Expr::Repeat(
            var,
            Box::new(start),
            Box::new(step),
            Box::new(until),
            rounds,
        ))
    }

    /// Notes the words that may start a value, for completion; returns `w`.
    pub(super) fn note_value_words<'w>(&self, w: &'w str) -> &'w str {
        for v in ["the", "its", "true", "false", "negative"] {
            self.probe(self.i, Expected::Word(v.into()));
        }
        self.probe(self.i, Expected::Upper("an enumeration value".into()));
        w
    }
}
