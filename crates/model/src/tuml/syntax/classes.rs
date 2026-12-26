//! Enumerations, classes, attributes, types and ranges, derived values and rules.

use super::formats::Bounds;
use super::*;

/// The built-in types, as they are written.
pub const TYPES: [&str; 8] = [
    "text",
    "integer",
    "decimal",
    "boolean",
    "identifier",
    "moment",
    "date",
    "measure",
];

impl<'t> Parser<'t> {
    /// `personal data`, `secret` or `not personal data`, after a comma
    /// (steps 58 and 59).
    pub(super) fn mark(&mut self) -> Result<Option<Mark>, Error> {
        let mark = if self.eat_word("personal") {
            self.word("data")?;
            Mark::Personal
        } else if self.eat_word("secret") {
            Mark::Secret
        } else if self.eat_word("not") {
            self.word("personal")?;
            self.word("data")?;
            Mark::NotPersonal
        } else {
            return Ok(None);
        };
        Ok(Some(mark))
    }

    /// Whether a mark follows a comma here: the comma may belong to what
    /// comes after a type (`gives integer, decreasing the n:`).
    pub(super) fn at_mark(&self) -> bool {
        self.at(&Tok::Comma)
            && ["personal", "secret", "not"]
                .iter()
                .any(|w| self.is_word_at(1, w))
    }

    /// Note on the last error the lines skipped because of it: from the line
    /// of token `start` to the line where parsing resumes (excluded).
    pub(super) fn mark_skipped(&mut self, start: usize) {
        let from = self.tokens[start.min(self.tokens.len() - 1)].pos.line;
        let to = if *self.peek() == Tok::Eof {
            u32::MAX
        } else {
            self.tokens[self.i].pos.line
        };
        if let Some(e) = self.errors.last_mut() {
            e.more.get_or_insert_default().skipped = Some((from, to));
        }
    }

    /// After an error in a list item (an attribute, a transition) that began
    /// at token `start`: skip to the next item of the same list (a "-" first
    /// on its line, at the column of the failed one), or to the next
    /// declaration (a word at column 1).
    pub(super) fn skip_item(&mut self, start: usize) {
        let column = self.tokens[start].pos.column;
        if self.i == start {
            self.bump();
        }
        while *self.peek() != Tok::Eof {
            let t = &self.tokens[self.i];
            let first_on_line = self.tokens[self.i - 1].pos.line < t.pos.line;
            if first_on_line
                && (t.tok == Tok::Dash && t.pos.column == column
                    || t.pos.column == 1 && matches!(t.tok, Tok::Word(_)))
            {
                break;
            }
            self.bump();
        }
    }

    pub(super) fn multiplicity(&mut self) -> Result<Mult, Error> {
        if self.eat_word("optional") {
            Ok(Mult::Optional)
        } else if self.is_word("list") {
            self.bump();
            self.word("of")?;
            Ok(Mult::List)
        } else if self.is_word("one") {
            self.bump();
            self.word("or")?;
            self.word("more")?;
            Ok(Mult::OneOrMore)
        } else {
            Ok(Mult::One)
        }
    }

    /// A range after a type: `from [negative] N to [negative] M`, or with a
    /// bound excluded (`greater than N and at most M`, `at least N and less
    /// than M`, `greater than N and less than M`), or with one bound only
    /// (`at least N`, `greater than N`, `at most M`, `less than M`); the
    /// gate keeps those for decimals. For a measure with `decimals`
    /// decimals, bounds in counts of its resolution (`from 0.6 to 30` with
    /// 2 is 60 to 3000); for a decimal (`plain`), counts of the decimals its
    /// bounds are written with (`from 0.05 to 1` is 5 to 100, with 2). A
    /// range with one bound has it as both its min and its max.
    pub(super) fn range_with(
        &mut self,
        decimals: u32,
        plain: bool,
    ) -> Result<Option<RangeDecl>, Error> {
        let pos = self.pos();
        let (mut min_excluded, mut max_excluded) = (false, false);
        let (mut below, mut above) = (false, false);
        let (lo, hi) = if self.eat_word("from") {
            let lo = self.bound_text()?;
            self.word("to")?;
            (lo, self.bound_text()?)
        } else if self.is_word("greater") {
            self.bump();
            self.word("than")?;
            let lo = self.bound_text()?;
            min_excluded = true;
            if !self.eat_word("and") {
                above = true;
                (lo.clone(), lo)
            } else {
                max_excluded = if self.eat_word("less") {
                    self.word("than")?;
                    true
                } else {
                    self.word("at")?;
                    self.word("most")?;
                    false
                };
                (lo, self.bound_text()?)
            }
        } else if self.is_word("at") && self.is_word_at(1, "least") {
            self.bump();
            self.bump();
            let lo = self.bound_text()?;
            if !self.eat_word("and") {
                above = true;
                (lo.clone(), lo)
            } else {
                if self.is_word("at") && self.is_word_at(1, "most") {
                    return Err(Error::at(
                        self.pos(),
                        "write \"from N to M\" when both bounds are in the range",
                    ));
                }
                self.word("less")?;
                self.word("than")?;
                max_excluded = true;
                (lo, self.bound_text()?)
            }
        } else if self.is_word("at") && self.is_word_at(1, "most") {
            self.bump();
            self.bump();
            below = true;
            let hi = self.bound_text()?;
            (hi.clone(), hi)
        } else if self.is_word("less") && self.is_word_at(1, "than") {
            self.bump();
            self.bump();
            below = true;
            max_excluded = true;
            let hi = self.bound_text()?;
            (hi.clone(), hi)
        } else {
            return Ok(None);
        };
        // A decimal's bounds are counted at the decimals written.
        let places = |b: &(bool, String, Pos)| {
            b.1.split_once('.')
                .map_or(0, |(_, f)| f.trim_end_matches('0').len() as u32)
        };
        let scale = if plain && decimals == 0 {
            places(&lo).max(places(&hi))
        } else {
            decimals
        };
        if scale > 9 {
            return Err(Error::at(pos, "a bound has more than 9 decimals"));
        }
        let count = |b: &(bool, String, Pos)| -> Result<i64, Error> {
            if scale == 0 && b.1.contains('.') && !plain {
                return Err(Error::at(b.2, "a whole number (a bound of the range)"));
            }
            let v = crate::decimals::count(&b.1, scale).ok_or_else(|| {
                Error::at(
                    b.2,
                    format!("{} is not a number with at most {scale} decimals", b.1),
                )
            })?;
            Ok(if b.0 { -v } else { v })
        };
        Ok(Some(RangeDecl {
            min: count(&lo)?,
            max: count(&hi)?,
            decimals: (plain && decimals == 0 && scale > 0).then_some(scale as u8),
            ends: RangeEnds::new(min_excluded, max_excluded, below, above),
            pos,
        }))
    }

    /// A bound as written: its sign, its digits and where it is.
    fn bound_text(&mut self) -> Result<(bool, String, Pos), Error> {
        let negative = self.eat_word("negative");
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Number(n) => {
                self.bump();
                Ok((negative, n, pos))
            }
            _ => self.error("a number (a bound of the range)"),
        }
    }

    pub(super) fn bound(&mut self, decimals: u32) -> Result<i64, Error> {
        let negative = self.eat_word("negative");
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Number(n) if decimals > 0 || !n.contains('.') => {
                self.bump();
                let v = crate::decimals::count(&n, decimals).ok_or_else(|| {
                    Error::at(
                        pos,
                        format!("{n} is not a number with at most {decimals} decimals"),
                    )
                })?;
                Ok(if negative { -v } else { v })
            }
            _ => self.error("a whole number (a bound of the range)"),
        }
    }

    /// `with N decimals`, after the unit of a measure.
    pub(super) fn decimals(&mut self) -> Result<Option<u32>, Error> {
        if !self.is_word("with") {
            return Ok(None);
        }
        self.bump();
        let pos = self.pos();
        let n = match self.peek().clone() {
            Tok::Number(n) => n.parse::<u32>().ok().filter(|d| (1..=9).contains(d)),
            _ => None,
        };
        let Some(n) = n else {
            return self.error("a number of decimals, from 1 to 9");
        };
        self.bump();
        if !self.eat_word("decimals") {
            return Err(Error::at(pos, "write \"with N decimals\""));
        }
        Ok(Some(n))
    }

    pub(super) fn type_spec(&mut self) -> Result<TypeSpec, Error> {
        let mult = self.multiplicity()?;
        let (least, max) = if mult == Mult::List && (self.is_word("at") || self.is_word("exactly"))
        {
            self.list_bounds(false)?
        } else {
            (None, None)
        };
        let plural = matches!(mult, Mult::List | Mult::OneOrMore);
        let reference = if self.is_word("reference") || self.is_word("references") {
            let pos = self.pos();
            let used_plural = self.is_word("references");
            self.bump();
            if used_plural != plural {
                let want = if plural { "references" } else { "reference" };
                return Err(Error::at(pos, format!("write \"{want} to\" here")));
            }
            self.word("to")?;
            true
        } else {
            false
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
        Ok(TypeSpec {
            mult,
            least,
            max,
            reference,
            ty,
            length: length.most,
            min_length: length.least,
            format,
            unit,
            decimals,
            kind,
        })
    }

    /// `in UNIT`, after `measure`: the words of the unit, up to `from`,
    /// `initially`, a punctuation mark or the end of the line.
    pub(super) fn measure_unit(&mut self, ty: &Ident) -> Result<Option<UnitPhrase>, Error> {
        if ty.text != "measure" {
            return Ok(None);
        }
        self.word("in")?;
        let pos = self.pos();
        let line = pos.line;
        let mut words = Vec::new();
        loop {
            self.probe(self.i, Probe::Word("from"));
            match self.peek().clone() {
                Tok::Word(w)
                    if self.tokens[self.i].pos.line == line
                        && w != "from"
                        && w != "with"
                        && w != "initially"
                        && w != "greater"
                        && w != "at"
                        && w != "less"
                        && !is_upper(&w) =>
                {
                    self.bump();
                    words.push(w);
                }
                _ => break,
            }
        }
        if words.is_empty() {
            return self.error("a unit (millimetres, square metres, millilitres per hour)");
        }
        Ok(Some(UnitPhrase { words, pos }))
    }

    /// A type, or the kind of a text by its name in lowercase words
    /// (`email address`, step 59), whose type is then `text`.
    pub(super) fn type_or_kind(&mut self) -> Result<(Ident, Option<Name>), Error> {
        let named = match self.peek() {
            Tok::Word(w) => {
                !is_upper(w) && !TYPES.contains(&w.as_str()) && self.in_kind_name(self.pos().line)
            }
            _ => false,
        };
        if !named {
            self.probe(self.i, Probe::Name("a kind of text"));
            return Ok((self.type_name()?, None));
        }
        let pos = self.pos();
        let mut words = Vec::new();
        while self.in_kind_name(pos.line)
            && let Tok::Word(w) = self.peek().clone()
        {
            words.push(w);
            self.bump();
        }
        let ty = Ident {
            text: "text".into(),
            pos,
        };
        Ok((ty, Some(Name { words, pos })))
    }

    /// Whether the next token is a word of the name of a kind that started
    /// on `line`: a lowercase word that begins nothing written after a type.
    fn in_kind_name(&self, line: u32) -> bool {
        match self.peek() {
            Tok::Word(w) => {
                self.pos().line == line
                    && !is_upper(w)
                    && is_name_word(w)
                    && !["written", "from", "greater", "less", "at", "with", "of"]
                        .contains(&w.as_str())
            }
            _ => false,
        }
    }

    pub(super) fn type_name(&mut self) -> Result<Ident, Error> {
        for w in TYPES {
            self.probe(self.i, Probe::Word(w));
        }
        self.probe(self.i, Probe::Upper("a type name"));
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Word(w)
                if is_upper(&w)
                    || TYPES
                    .contains(&w.as_str()) =>
            {
                self.bump();
                Ok(Ident { text: w, pos })
            }
            _ => self.error(
                "a type (text, integer, decimal, boolean, identifier, moment, date, measure or a type name)",
            ),
        }
    }
}

/// Lowercase words separated by single spaces: the name of a rule or a
/// preference.
pub(super) fn lowercase_words(name: &str) -> bool {
    !name.is_empty()
        && name
            .split(' ')
            .all(|w| !w.is_empty() && w.starts_with(|c: char| c.is_ascii_lowercase()))
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ')
}
