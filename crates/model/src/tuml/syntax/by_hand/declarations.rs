//! The hand-written reading of a model and of most of its declarations
//! (before step 56b), kept for the tests only: the oracle of the parser
//! compiled from `model/grammar/tuml.print.ebnf` ([`super::models`]). The
//! types, values and conditions inside are the model parser's, shared by
//! both.

use super::super::classes::lowercase_words;
use super::super::*;

impl Parser<'_> {
    pub(super) fn document(&mut self) -> Result<Document, Error> {
        self.word("Model")?;
        let name = self.upper("a model name")?;
        self.punct(Tok::Comma)?;
        self.word("version")?;
        let version = self.version(&name)?;
        let (uses, libraries) = if self.at(&Tok::Comma) {
            self.bump();
            self.uses()?
        } else {
            (Vec::new(), Vec::new())
        };
        self.punct(Tok::Period)?;
        let description = self.description();
        let mut decls = Vec::new();
        let mut lines = Vec::new();
        loop {
            // Notes what may start a declaration, for completion.
            let _ = self.starts_declaration();
            if self.at(&Tok::Eof) {
                break;
            }
            let start = self.i;
            match self.declaration() {
                Ok(d) => {
                    lines.push(self.tokens[start].pos.line);
                    decls.push(d);
                }
                Err(e) if self.recover => {
                    self.errors.push(e);
                    if *self.peek() == Tok::Eof {
                        // Nothing left to resume at (and what the end
                        // allows stays as the error found it).
                        self.mark_skipped(start);
                        break;
                    }
                    self.skip_declaration();
                    self.mark_skipped(start);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(Document {
            name,
            version,
            uses,
            libraries,
            description,
            decls,
            lines,
        })
    }

    pub(super) fn declaration(&mut self) -> Result<Decl, Error> {
        self.declaration_in(true)
    }

    /// `full`: a complete declaration as in a model. In a patch (`full` false),
    /// a state machine may omit its states line when only transitions are added.
    pub(super) fn declaration_in(&mut self, full: bool) -> Result<Decl, Error> {
        if self.starts_declaration() {
            self.declaration_started(full)
        } else {
            self.error(
                "a declaration (\"A\", \"An\", \"Rule\", \"Preference\", \"State machine\", \"Association\", \"Operation\", \"Query\", \"Requirement\", \"Scenario\", \"Examples\" or \"The\")",
            )
        }
    }

    /// A declaration whose first word [`Self::starts_declaration`] found
    /// (and noted for completion) already.
    pub(super) fn declaration_started(&mut self, full: bool) -> Result<Decl, Error> {
        let Tok::Word(w) = self.peek() else {
            unreachable!("a declaration starts with a word")
        };
        match w.as_str() {
            // `A Viewer may …`, `A Viewer is an actor` (step 36): looked at
            // only after a capitalised name, as the compiled reader does.
            "A" | "An" if self.upper_at(1) && self.is_word_at(2, "may") => self.right(),
            "A" | "An"
                if self.upper_at(1)
                    && self.is_word_at(2, "is")
                    && self.is_word_at(3, "an")
                    && self.is_word_at(4, "actor") =>
            {
                self.actor()
            }
            "A" if self.is_word_at(1, "text") => self.text_maximum(),
            "A" | "An" => self.enum_or_class(),
            "Rule" => self.rule(),
            "Preference" => self.preference(),
            "State" => self.statemachine(full),
            "Association" => self.association(),
            "Operation" => self.operation_decl(),
            "Query" => self.query(),
            "Requirement" => self.requirement(),
            "Scenario" => self.scenario(),
            "Examples" => self.examples(),
            _ if matches!(self.peek_at(1), Tok::Word(w) if is_upper(w)) => self.instance(),
            _ => self.derived(),
        }
    }

    /// `is defined in code.` and the description after it.
    pub(super) fn defined_in_code(
        &mut self,
        kind: CodeDeclKind,
        name: String,
        quoted: bool,
        pos: Pos,
    ) -> Result<Decl, Error> {
        self.word("is")?;
        self.word("defined")?;
        self.word("in")?;
        // A type of another model (a capitalised name), or code.
        let model = if kind == CodeDeclKind::Type
            && !quoted
            && matches!(self.peek(), Tok::Word(w) if is_upper(w))
        {
            Some(self.upper("a model name")?)
        } else {
            self.word("code")?;
            None
        };
        self.punct(Tok::Period)?;
        Ok(Decl::Code {
            kind,
            name,
            quoted,
            pos,
            description: self.description(),
            model,
        })
    }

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
            return self.format_after_name(name, synonyms);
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
    pub(super) fn class_rest(&mut self) -> Result<(Vec<AttrDecl>, Option<String>), Error> {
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
    pub(super) fn other_names(&mut self, what: &'static str) -> Result<Vec<Ident>, Error> {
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
        what: &'static str,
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
    pub(super) fn other_lower_names(&mut self, what: &'static str) -> Result<Vec<Name>, Error> {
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
            self.probe(self.i, Probe::Word("for"));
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

    /// `A text has at most 200 characters unless it says otherwise.`
    pub(super) fn text_maximum(&mut self) -> Result<Decl, Error> {
        let pos = self.pos();
        for w in ["A", "text", "has", "at", "most"] {
            self.word(w)?;
        }
        let at = self.pos();
        let most = self.bound(0)?;
        if most < 1 {
            return Err(Error::at(at, "a text holds at least 1"));
        }
        for w in ["characters", "unless", "it", "says", "otherwise"] {
            self.word(w)?;
        }
        self.punct(Tok::Period)?;
        Ok(Decl::TextMaximum { most, pos })
    }

    /// `text written as PATTERN.` or `text of exactly 16 characters,
    /// personal data.` (step 59), after `A NAME is`: at least one of a
    /// length, a pattern and a mark.
    pub(super) fn format_after_name(
        &mut self,
        name: Ident,
        synonyms: Vec<Ident>,
    ) -> Result<Decl, Error> {
        self.word("text")?;
        let length = self.text_length()?;
        let pattern = if self.eat_word("written") {
            self.word("as")?;
            Some(self.pattern_sequence(false)?)
        } else {
            None
        };
        let marked = self.at_mark();
        if !marked && pattern.is_none() && length.least.is_none() && length.most.is_none() {
            return self.error(
                "\"written as\", a length (\"of at most 80 characters\") or a mark (\", personal data\")",
            );
        }
        let mark = if marked {
            self.bump();
            self.mark()?
        } else {
            None
        };
        self.punct(Tok::Period)?;
        Ok(Decl::Format {
            name,
            synonyms,
            length: length.most,
            min_length: length.least,
            mark,
            pattern,
            description: self.description(),
        })
    }

    /// `The CLASS NAME has:` then `- NAME: VALUE` per line, several values
    /// separated by commas and `and`; or `The CLASS NAME.` with none.
    pub(super) fn instance(&mut self) -> Result<Decl, Error> {
        self.word("The")?;
        let class = self.upper("a class name")?;
        let name = self.upper("the name of the instance")?;
        if self.at(&Tok::Period) {
            self.bump();
            let description = self.description();
            return Ok(Decl::Instance(Box::new(InstanceDecl {
                name,
                class,
                slots: Vec::new(),
                description,
            })));
        }
        self.word("has")?;
        self.punct(Tok::Colon)?;
        let description = self.description();
        let mut slots = Vec::new();
        loop {
            self.punct(Tok::Dash)?;
            let name = self.name("an attribute or the end of an association")?;
            self.punct(Tok::Colon)?;
            let mut values = vec![self.factor()?];
            while self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
                values.push(self.factor()?);
            }
            slots.push(SlotDecl { name, values });
            if !self.at(&Tok::Dash) {
                break;
            }
        }
        Ok(Decl::Instance(Box::new(InstanceDecl {
            name,
            class,
            slots,
            description,
        })))
    }

    /// `Preference "NAME" for a CLASS:` CONDITION`.` then its items, in this
    /// order, each on its own line: `- weight N`, `- applies if CONDITION`,
    /// `- conflicts with "A", "B" and "C"`, `- source "TEXT"`, `- fix: set
    /// the X to V and set …`; then its description.
    pub(super) fn preference(&mut self) -> Result<Decl, Error> {
        self.word("Preference")?;
        let name_pos = self.pos();
        let name = match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                s
            }
            _ => return self.error("the preference name in quotes"),
        };
        if !lowercase_words(&name) {
            return Err(Error::at(
                name_pos,
                "a preference name is lowercase words separated by single spaces",
            ));
        }
        self.word("for")?;
        self.lower_article()?;
        let context = self.upper("a class name")?;
        self.punct(Tok::Colon)?;
        let condition = self.condition()?;
        self.punct(Tok::Period)?;
        let mut weight = None;
        let mut applies = None;
        let mut conflicts = Vec::new();
        let mut source = None;
        let mut fix = Vec::new();
        let item = |p: &Self, w: &'static str| p.at(&Tok::Dash) && p.is_word_at(1, w);
        if item(self, "weight") {
            self.bump();
            self.bump();
            let pos = self.pos();
            weight = Some((self.bound(0)?, pos));
        }
        if item(self, "applies") {
            self.bump();
            self.bump();
            self.word("if")?;
            applies = Some(self.condition()?);
        }
        if item(self, "conflicts") {
            self.bump();
            self.bump();
            self.word("with")?;
            loop {
                let pos = self.pos();
                match self.peek().clone() {
                    Tok::Str(s) => {
                        self.bump();
                        conflicts.push((s, pos));
                    }
                    _ => return self.error("the name of a preference in quotes"),
                }
                if !(self.at(&Tok::Comma) || self.is_word("and")) {
                    break;
                }
                self.bump();
            }
        }
        if item(self, "source") {
            self.bump();
            self.bump();
            match self.peek().clone() {
                Tok::Str(s) => {
                    self.bump();
                    source = Some(s);
                }
                _ => return self.error("the source in quotes"),
            }
        }
        if item(self, "fix") {
            self.bump();
            self.bump();
            self.punct(Tok::Colon)?;
            loop {
                self.word("set")?;
                self.word("the")?;
                let target = self.name("an attribute name")?;
                self.word("to")?;
                fix.push((target, self.value()?));
                if !self.eat_word("and") {
                    break;
                }
            }
        }
        let description = self.description();
        Ok(Decl::Preference(Box::new(PreferenceDecl {
            name,
            name_pos,
            context,
            condition,
            weight,
            applies,
            conflicts,
            source,
            fix,
            description,
        })))
    }
}
