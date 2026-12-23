//! Values: arithmetic, units, conversions, conditional values
//! (`(A if C, otherwise B)`), positions and repetitions (grammar module
//! `values`; formulas will join here, step 57).

use super::*;

impl<'t> Parser<'t> {
    /// A value in words, or as a formula (`formulas.rs`): the word or
    /// symbol after its first factor decides.
    pub(super) fn value(&mut self) -> Result<Expr, Error> {
        if self.at_formula_start() {
            return self.formula(None);
        }
        let first = self.factor()?;
        if self.at_formula_operator() {
            return self.formula(Some(first));
        }
        let power = self.power_from(first)?;
        let term = self.term_from(power)?;
        self.value_from(term)
    }

    fn value_from(&mut self, mut e: Expr) -> Result<Expr, Error> {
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
        let power = self.power()?;
        self.term_from(power)
    }

    fn term_from(&mut self, mut e: Expr) -> Result<Expr, Error> {
        while self.eat_word("times") {
            let rhs = self.factor()?;
            e = Expr::Binary(BinOp::Times, Box::new(e), Box::new(rhs));
        }
        Ok(e)
    }

    /// `2 to the power of the bits` (step 28c): binds tighter than
    /// `times`; the exponent is one factor.
    fn power(&mut self) -> Result<Expr, Error> {
        let base = self.factor()?;
        self.power_from(base)
    }

    fn power_from(&mut self, base: Expr) -> Result<Expr, Error> {
        let pos = self.pos();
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
