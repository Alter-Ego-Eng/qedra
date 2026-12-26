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
    pub(super) fn enum_or_class(&mut self) -> Result<Decl, Error> {
        self.article()?;
        if let Tok::Str(s) = self.peek().clone() {
            let pos = self.pos();
            self.bump();
            return self.defined_in_code(CodeDeclKind::Type, s, true, pos);
        }
        let name = self.upper("a type name")?;
        if self.is_word("is") && self.is_word_at(1, "defined") {
            return self.defined_in_code(CodeDeclKind::Type, name.text, false, name.pos);
        }
        // `A Customer, also called Client, has:` (step 37a).
        let mut synonyms = Vec::new();
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("also")?;
            self.word("called")?;
            loop {
                synonyms.push(self.upper("another name of the class")?);
                if !self.eat_word("or") {
                    break;
                }
            }
            self.punct(Tok::Comma)?;
            if !self.is_word("has")
                && !self.is_word("belongs")
                && !(self.is_word("is") && !self.is_word_at(1, "one"))
            {
                return self
                    .error("\"has\" or \"is a kind of\" (an enumeration has no other names)");
            }
        }
        if self.eat_word("has") {
            // `A Light has no attributes.`: a thing known by its state alone.
            if self.eat_word("no") {
                self.word("attributes")?;
                self.punct(Tok::Period)?;
                return Ok(Decl::Class {
                    name,
                    synonyms,
                    is_abstract: false,
                    superclass: None,
                    attrs: Vec::new(),
                    description: self.description(),
                    owners: Vec::new(),
                });
            }
            self.punct(Tok::Colon)?;
            let description = self.description();
            let attrs = self.attributes()?;
            return Ok(Decl::Class {
                name,
                synonyms,
                is_abstract: false,
                superclass: None,
                attrs,
                description,
                owners: Vec::new(),
            });
        }
        // `A Load belongs to a Floor or a Wall and has:`: the owners of its
        // objects, exactly one of which owns each.
        if self.eat_word("belongs") {
            self.word("to")?;
            self.lower_article()?;
            let first = self.upper("the class of an owner")?;
            self.word("or")?;
            self.lower_article()?;
            let second = self.upper("the class of the other owner")?;
            let (attrs, description) = self.class_rest()?;
            return Ok(Decl::Class {
                name,
                synonyms,
                is_abstract: false,
                superclass: None,
                attrs,
                description,
                owners: vec![first, second],
            });
        }
        self.word("is")?;
        if self.is_word("text") {
            return self.format_declaration(name, synonyms);
        }
        if self.eat_word("one") {
            self.word("of")?;
            self.punct(Tok::Colon)?;
            let mut description = self.description();
            let mut literals = Vec::new();
            if self.at(&Tok::Dash) {
                // Long form: one value per line, each with an optional description.
                while self.at(&Tok::Dash) {
                    self.bump();
                    let name = self.upper("an enumeration value")?;
                    let synonyms = self.other_names("another name of the value")?;
                    literals.push(LiteralDecl {
                        name,
                        synonyms,
                        description: self.description(),
                    });
                }
            } else {
                if description.is_some() {
                    return self.error("an enumeration value (a description of a one-line enumeration goes after its \".\")");
                }
                loop {
                    let name = self.upper("an enumeration value")?;
                    let synonyms = self.other_names("another name of the value")?;
                    literals.push(LiteralDecl {
                        name,
                        synonyms,
                        description: None,
                    });
                    if !self.at(&Tok::Comma) {
                        break;
                    }
                    self.bump();
                }
                self.punct(Tok::Period)?;
                description = self.description();
            }
            return Ok(Decl::Enum {
                name,
                literals,
                description,
            });
        }
        let (is_abstract, superclass) = if self.eat_word("abstract") {
            (true, None)
        } else if self.is_word("a") || self.is_word("an") {
            self.lower_article()?;
            let is_abstract = self.eat_word("abstract");
            self.word("kind")?;
            self.word("of")?;
            (is_abstract, Some(self.upper("a type name")?))
        } else {
            return self.error(
                "\"one of\", \"abstract\", \"a kind of\", \"text written as\" or \"defined in code\"",
            );
        };
        let (attrs, description) = self.class_rest()?;
        Ok(Decl::Class {
            name,
            synonyms,
            is_abstract,
            superclass,
            attrs,
            description,
            owners: Vec::new(),
        })
    }

    /// `and has:` and the attributes, or `.`, after what a class is.
    fn class_rest(&mut self) -> Result<(Vec<AttrDecl>, Option<String>), Error> {
        if self.eat_word("and") {
            self.word("has")?;
            self.punct(Tok::Colon)?;
            let description = self.description();
            Ok((self.attributes()?, description))
        } else {
            self.punct(Tok::Period)?;
            Ok((Vec::new(), self.description()))
        }
    }

    pub(super) fn attributes(&mut self) -> Result<Vec<AttrDecl>, Error> {
        let mut attrs = Vec::new();
        loop {
            let start = self.i;
            match self.attribute() {
                Ok(a) => attrs.push(a),
                Err(e) if self.recover && start < self.i && *self.peek() != Tok::Eof => {
                    self.errors.push(e);
                    self.skip_item(start);
                    self.mark_skipped(start);
                }
                Err(e) => return Err(e),
            }
            if !self.at(&Tok::Dash) {
                return Ok(attrs);
            }
        }
    }

    /// `(also called Economy or Eco)` after a value's or a state's name
    /// (step 37a): none when no `(also` follows.
    pub(super) fn other_names(&mut self, what: &str) -> Result<Vec<Ident>, Error> {
        let mut out = Vec::new();
        if self.at(&Tok::LParen) && self.is_word_at(1, "also") {
            self.bump();
            self.also_called_upper(what, &mut out)?;
            self.punct(Tok::RParen)?;
        }
        Ok(out)
    }

    /// `also called X (or Y)*`, capitalised names.
    pub(super) fn also_called_upper(
        &mut self,
        what: &str,
        out: &mut Vec<Ident>,
    ) -> Result<(), Error> {
        self.word("also")?;
        self.word("called")?;
        loop {
            out.push(self.upper(what)?);
            if !self.eat_word("or") {
                return Ok(());
            }
        }
    }

    /// `, also called x (or y)*`, lowercase names, after an attribute's or
    /// an end's name: none when no comma follows.
    pub(super) fn other_lower_names(&mut self, what: &str) -> Result<Vec<Name>, Error> {
        let mut out = Vec::new();
        if self.at(&Tok::Comma) {
            self.bump();
            self.word("also")?;
            self.word("called")?;
            loop {
                out.push(self.name(what)?);
                if !self.eat_word("or") {
                    break;
                }
            }
        }
        Ok(out)
    }

    pub(super) fn attribute(&mut self) -> Result<AttrDecl, Error> {
        {
            self.punct(Tok::Dash)?;
            let name = self.name("an attribute name")?;
            // `- email, also called mail address: text` (step 37a).
            let synonyms = self.other_lower_names("another name of the attribute")?;
            self.punct(Tok::Colon)?;
            let spec = self.type_spec()?;
            let range = self.range_with(spec.decimals.unwrap_or(0), spec.ty.text == "decimal")?;
            // After the type and range, a comma is `, the caller who creates
            // it` or `, initially`: a missing word is reported (and repaired)
            // where it belongs. Then, or at once, `, personal data` or `,
            // secret`.
            let mut initial = None;
            let mut creator = false;
            let mut mark = None;
            if self.at(&Tok::Comma) {
                self.bump();
                mark = self.mark()?;
                if mark.is_some() {
                } else if self.eat_word("the") {
                    for w in ["caller", "who", "creates", "it"] {
                        self.word(w)?;
                    }
                    creator = true;
                } else {
                    self.word("initially")?;
                    initial = Some(self.factor()?);
                }
                if mark.is_none() && self.at(&Tok::Comma) {
                    self.bump();
                    mark = self.mark()?;
                    if mark.is_none() {
                        self.word("personal")?;
                    }
                }
            }
            let description = self.description();
            Ok(AttrDecl {
                name,
                synonyms,
                spec,
                range,
                initial,
                creator,
                mark,
                description,
            })
        }
    }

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
            self.probe(self.i, Expected::Word("from".into()));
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
            self.probe(self.i, Expected::Name("a kind of text".into()));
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
            self.probe(self.i, Expected::Word(w.into()));
        }
        self.probe(self.i, Expected::Upper("a type name".into()));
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

    /// `The NAME of a CLASS is VALUE.`, then its description.
    pub(super) fn derived(&mut self) -> Result<Decl, Error> {
        self.word("The")?;
        let name = self.element_name()?;
        self.word("of")?;
        self.lower_article()?;
        let context = self.upper("a class name")?;
        self.word("is")?;
        let value = self.value()?;
        self.punct(Tok::Period)?;
        let description = self.description();
        Ok(Decl::Derived {
            name,
            context,
            value,
            description,
        })
    }

    pub(super) fn rule(&mut self) -> Result<Decl, Error> {
        self.word("Rule")?;
        let name_pos = self.pos();
        let name = match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                s
            }
            _ => return self.error("the rule name in quotes"),
        };
        if !lowercase_words(&name) {
            return Err(Error::at(
                name_pos,
                "a rule name is lowercase words separated by single spaces",
            ));
        }
        if self.recover && !self.is_word("for") && (self.is_word("a") || self.is_word("an")) {
            // `for` left out (`Rule "x" an Order:`): reported, and the rest
            // read as if it were there, so the condition is checked too.
            self.probe(self.i, Expected::Word("for".into()));
            let mut e = self.error_value("\"for\"");
            // Nothing was skipped but the header itself: the names of the
            // condition are checked.
            e.more = Some(Box::new(crate::tuml::More {
                skipped: Some((e.pos.line, e.pos.line + 1)),
                ..Default::default()
            }));
            self.errors.push(e);
        } else {
            self.word("for")?;
        }
        self.lower_article()?;
        let context = self.upper("a type name")?;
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
        let condition = self.condition()?;
        self.punct(Tok::Period)?;
        let description = self.description();
        Ok(Decl::Rule {
            name,
            name_pos,
            context,
            params,
            condition,
            description,
        })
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
