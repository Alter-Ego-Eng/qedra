//! What the parser compiled from the model's printing grammar calls (step
//! 56b): the self cartridge compiles `model/grammar/tuml.print.ebnf` into
//! `generated/self/rust/model_parser.rs`, which decides each declaration
//! from its first words and reads it, and which `tuml::parse` and patches
//! read models with.
//!
//! The reader is the model's parser itself, with a function for each class
//! of words of the grammar (`TUML_UPPER`) and for each rule the grammar
//! leaves to it (`? parsed … ?`: types, values, conditions), read from the
//! same tokens. Each gives a part of the syntax tree the resolver reads;
//! the compiled parser keeps those of an object in its parts, and here they
//! become the declaration, attribute or parameter they are ([`Made`]).
//!
//! A name of several words ends at a word of the language, before the
//! phrases the grammar lists (`? names end before "followed" "by", "in"
//! TUML_UNIT, "that" ?`), and where the words after it begin what its rule
//! reads next: the compiled parser gives each name its follow (`for` and
//! an article after the name of an operation). No Rust here says where a
//! name ends, what a part is called in an error, or what a choice expects.
//!
//! After an error, reading resumes at the next declaration ([`Parser::resume`]),
//! or at the next item of the list the error is in ([`Parser::item`]); a word
//! left out before an article is reported and read on
//! ([`Parser::word_before_article`]).

use super::classes::lowercase_words;
use super::formats::Bounds;
use super::*;
use crate::ir::Pattern;

mod made;
pub use super::model_words::*;

/// What each class of words, and each rule left to the model's parser, is
/// read as.
pub(crate) mod read {
    use crate::tuml::syntax;

    pub(crate) type TumlUpper = syntax::Ident;
    pub(crate) type TumlLast = syntax::Ident;
    pub(crate) type TumlAClass = syntax::Ident;
    pub(crate) type TumlLower = syntax::Name;
    pub(crate) type TumlName = syntax::Name;
    pub(crate) type TumlShort = syntax::Name;
    pub(crate) type TumlNameShort = syntax::Name;
    pub(crate) type TumlWords = syntax::Name;
    pub(crate) type TumlWordsShort = syntax::Name;
    pub(crate) type TumlEach = syntax::Name;
    pub(crate) type TumlQuotedWords = (String, crate::tuml::Pos);
    pub(crate) type TumlRequirementName = (String, crate::tuml::Pos);
    pub(crate) type TumlString = (String, crate::tuml::Pos);
    pub(crate) type TumlCodeOperation = super::Symbol;
    pub(crate) type TumlPlace = Option<syntax::Ident>;
    pub(crate) type TumlLength = i64;
    pub(crate) type TumlNumber = i64;
    pub(crate) type TumlInteger = (i64, crate::tuml::Pos);
    /// Its milliseconds, and where it is.
    pub(crate) type TumlDuration = (i64, crate::tuml::Pos);
    pub(crate) type TumlTrace = syntax::TraceItem;
    pub(crate) type TumlVersion = i64;
    pub(crate) type TumlDescription = String;
    pub(crate) type Block = syntax::Decl;
    pub(crate) type UsesList = (Vec<syntax::Ident>, Vec<syntax::Ident>);
    pub(crate) type AttributeType = (syntax::TypeSpec, Option<syntax::RangeDecl>);
    pub(crate) type Factor = syntax::Expr;
    pub(crate) type Value = syntax::Expr;
    pub(crate) type Condition = syntax::Expr;
    pub(crate) type ValueType = syntax::ParamDecl;
    pub(crate) type ListType = syntax::ParamDecl;
    pub(crate) type ResultType = syntax::ParamDecl;
    pub(crate) type CaseCondition = syntax::Expr;
    pub(crate) type KindTest = (syntax::Name, syntax::Ident);
    pub(crate) type FormatLength = super::Bounds;
    pub(crate) type Pattern = super::Pattern;
    pub(crate) type ParticipantType = (syntax::Mult, syntax::Ident);
    pub(crate) type ReadingWords = Vec<String>;
    pub(crate) type SetValue = syntax::Expr;
    /// The operation called, its arguments, and whether it may refuse.
    pub(crate) type Call = (syntax::Name, Vec<syntax::Expr>, bool);
    pub(crate) type OrderKey = syntax::Name;
    pub(crate) type SlotValues = Vec<syntax::Expr>;
    pub(crate) type ExampleValues = Vec<syntax::Expr>;
}

/// A word or a class of words of a phrase that ends a name.
pub(crate) enum End {
    Word(&'static str),
    Class(usize),
    /// A part the reader cannot test one word at a time: any word.
    Any,
}

/// A symbol of code: its text, whether in quotes, and where it is.
pub(crate) type Symbol = (String, bool, Pos);

/// The reader a compiled parser reads with.
pub(crate) type Reader<'t> = Parser<'t>;

/// What was read of a part of the model, made into the syntax tree.
pub(crate) trait Made {
    type Object;
    /// `at`: where the part begins.
    fn made(self, r: &mut Reader, at: Pos) -> Result<Self::Object, Error>;
}

/// Decisions and words.
impl Parser<'_> {
    /// Whether the text ends here, where the first rule repeats its
    /// objects: noted for completion, with the words a declaration begins
    /// with.
    #[inline]
    pub(crate) fn at_end(&self) -> bool {
        if self.stopped {
            return true;
        }
        let end = self.at(&Tok::Eof);
        if end {
            let _ = self.starts_declaration();
        }
        end
    }

    /// Whether the word `k` after the next is one of `class`.
    #[inline]
    pub(crate) fn starts(&self, k: usize, class: usize) -> bool {
        let tok = self.peek_at(k);
        match class {
            class::TUML_UPPER => matches!(tok, Tok::Word(w) if is_upper(w)),
            class::TUML_LOWER => matches!(tok, Tok::Word(w) if is_name_word(w)),
            class::TUML_QUOTED => matches!(tok, Tok::Str(_)),
            class::TUML_DESCRIPTION => matches!(tok, Tok::Description(_)),
            class::TUML_UNIT => self.unit_ahead(k),
            // Words, then `is`: `place order is defined in code`.
            class::TUML_CODE_OPERATION => {
                if matches!(tok, Tok::Str(_)) {
                    return true;
                }
                let words = (k..)
                    .take_while(|k| matches!(self.peek_at(*k), Tok::Word(w) if is_name_word(w)))
                    .count();
                words > 0 && self.is_word_at(k + words, "is")
            }
            // A patch leaves out the states of a machine it does not change.
            class::TUML_NO_STATES => {
                !self.full && !(self.at(&Tok::Dash) && self.is_word_at(1, "states"))
            }
            _ => false,
        }
    }

    /// [`Self::starts`], what is tested called `what`.
    pub(crate) fn starts_called(&self, k: usize, class: usize, what: &'static str) -> bool {
        self.probe(
            self.i + k,
            if class == class::TUML_UPPER {
                Probe::Upper(what)
            } else {
                Probe::Name(what)
            },
        );
        self.starts(k, class)
    }

    /// The error of a choice decided by the word `k` after the next, when
    /// it is none of those expected there.
    pub(crate) fn error_ahead(&mut self, k: usize, expected: &str) -> Error {
        for _ in 0..k {
            self.bump();
        }
        self.error_value(expected)
    }

    /// Reads `w`, which an error calls `what`.
    pub(crate) fn word_called(&mut self, w: &'static str, what: &str) -> Result<(), Error> {
        if self.eat_word(w) {
            Ok(())
        } else {
            self.error(what)
        }
    }

    /// Reads the punctuation `t`, which an error calls `what`.
    pub(crate) fn punct_called(&mut self, t: Tok, what: &str) -> Result<(), Error> {
        if self.at(&t) {
            self.bump();
            Ok(())
        } else {
            self.error(what)
        }
    }

    /// Whether a `-` begins an item here, which an error calls `what`.
    pub(crate) fn dash_called(&self, what: &str) -> Result<(), Error> {
        if self.at(&Tok::Dash) {
            Ok(())
        } else {
            self.error(what)
        }
    }

    /// Whether `w` is left out here (`Rule "x" a Pump:`): an article
    /// follows, and errors are recovered from.
    pub(crate) fn left_out(&self, _w: &'static str) -> bool {
        self.recover && matches!(self.peek(), Tok::Word(w) if w == "a" || w == "an")
    }

    /// Reads `w`, which an article follows. Recovering, `w` left out is
    /// reported, and the rest read as if it were there, so that it is
    /// checked too.
    pub(crate) fn word_before_article(&mut self, w: &'static str) -> Result<(), Error> {
        if self.eat_word(w) {
            return Ok(());
        }
        if !self.left_out(w) {
            return self.word(w);
        }
        let mut e = self.error_value(&format!("\"{w}\""));
        // Nothing was skipped but this line: the names after it are
        // checked.
        e.more = Some(Box::new(crate::tuml::More {
            skipped: Some((e.pos.line, e.pos.line + 1)),
            ..Default::default()
        }));
        self.errors.push(e);
        Ok(())
    }

    /// Whether one of the phrases `ends` begins at the next word, `w`.
    #[inline]
    fn ends_here(&self, w: &str, ends: &[&[End]]) -> bool {
        ends.iter().any(|phrase| {
            matches!(phrase[0], End::Word(x) if x == w)
                && phrase[1..].iter().enumerate().all(|(k, e)| match e {
                    End::Word(x) => matches!(self.peek_at(k + 1), Tok::Word(w) if w == x),
                    End::Class(c) => self.starts(k + 1, *c),
                    End::Any => true,
                })
        })
    }

    /// Reads a name of several words, called `what`: lowercase words that
    /// are not words of the language, the first always, each next one
    /// unless a phrase of `ends` (every name's) or of `follow` (what its
    /// rule reads after it) begins there.
    pub(crate) fn tuml_lower(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.probe(self.i, Probe::Name(what));
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek() {
            if !is_name_word(w)
                || self.ends_here(w, follow)
                || !words.is_empty() && self.ends_here(w, ends)
            {
                break;
            }
            words.push(w.clone());
            self.bump();
        }
        let Some(last) = words.last() else {
            return Err(self.reserved_in_name(what));
        };
        // `for` ends no name before `Pump`, but the article it lacks is
        // expected here.
        for phrase in follow {
            if let [End::Word(a), End::Word(b), ..] = phrase
                && a == last
            {
                self.probe(self.i, Probe::Word(b));
            }
        }
        Ok(Name { words, pos })
    }

    /// Reads the name of an attribute, an end or a value, as
    /// [`Self::tuml_lower`].
    #[inline]
    pub(crate) fn tuml_name(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.tuml_lower(what, ends, follow)
    }

    /// Reads a name that holds no `of`: `of` ends it, whatever follows.
    pub(crate) fn tuml_short(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        _follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.tuml_lower(what, ends, &[&[End::Word("of")]])
    }

    #[inline]
    pub(crate) fn tuml_upper(&mut self, what: &'static str) -> Result<Ident, Error> {
        self.upper(what)
    }

    #[inline]
    pub(crate) fn tuml_last(&mut self, what: &'static str) -> Result<Ident, Error> {
        self.upper(what)
    }

    #[inline]
    pub(crate) fn tuml_article(&mut self) -> Result<(), Error> {
        self.article()
    }

    #[inline]
    pub(crate) fn tuml_small_article(&mut self) -> Result<(), Error> {
        self.lower_article()
    }

    /// `a Floor`: a class named after its article.
    pub(crate) fn tuml_a_class(&mut self, what: &'static str) -> Result<Ident, Error> {
        self.lower_article()?;
        self.upper(what)
    }

    /// A name in quotes of lowercase words: `what` is `the rule name in
    /// quotes`.
    pub(crate) fn tuml_quoted_words(&mut self, what: &str) -> Result<(String, Pos), Error> {
        let pos = self.pos();
        let (name, _) = self.tuml_string(what)?;
        if !lowercase_words(&name) {
            let what = what
                .trim_start_matches("the ")
                .trim_end_matches(" in quotes");
            return Err(Error::at(
                pos,
                format!("a {what} is lowercase words separated by single spaces"),
            ));
        }
        Ok((name, pos))
    }

    /// The name of a requirement, in quotes.
    pub(crate) fn tuml_requirement_name(&mut self) -> Result<(String, Pos), Error> {
        let pos = self.pos();
        Ok((self.requirement_name()?, pos))
    }

    /// A text in quotes.
    pub(crate) fn tuml_string(&mut self, what: &str) -> Result<(String, Pos), Error> {
        let pos = self.pos();
        let Tok::Str(s) = self.peek() else {
            return self.error(what);
        };
        let s = s.clone();
        self.bump();
        Ok((s, pos))
    }

    /// An operation of code: words, or its symbol in quotes.
    pub(crate) fn tuml_code_operation(&mut self) -> Result<Symbol, Error> {
        if let Tok::Str(_) = self.peek() {
            let (s, pos) = self.tuml_string("")?;
            return Ok((s, true, pos));
        }
        let name = self.name("an operation name")?;
        Ok((name.words.join(" "), false, name.pos))
    }

    /// A type of code: its name, or its symbol in quotes.
    pub(crate) fn tuml_code_type(&mut self) -> Result<Symbol, Error> {
        if let Tok::Str(_) = self.peek() {
            let (s, pos) = self.tuml_string("")?;
            return Ok((s, true, pos));
        }
        let name = self.upper("a type name")?;
        Ok((name.text, false, name.pos))
    }

    /// Where a type is defined: `code`, or a model.
    pub(crate) fn tuml_place(&mut self) -> Result<Option<Ident>, Error> {
        if self.upper_at(0) {
            return Ok(Some(self.upper("a model name")?));
        }
        self.word("code")?;
        Ok(None)
    }

    /// The most characters of a text, at least 1.
    pub(crate) fn tuml_length(&mut self, what: &str) -> Result<i64, Error> {
        let (n, pos) = self.tuml_integer(what)?;
        if n < 1 {
            return Err(Error::at(pos, "a text holds at least 1"));
        }
        Ok(n)
    }

    /// A whole number, `negative 3` one below zero.
    pub(crate) fn tuml_integer(&mut self, what: &str) -> Result<(i64, Pos), Error> {
        let pos = self.pos();
        let negative = self.eat_word("negative");
        let n = self.tuml_number(what)?;
        Ok((if negative { -n } else { n }, pos))
    }

    /// A whole number.
    pub(crate) fn tuml_number(&mut self, what: &str) -> Result<i64, Error> {
        if let Tok::Number(n) = self.peek()
            && let Ok(n) = n.parse()
        {
            self.bump();
            return Ok(n);
        }
        self.error(what)
    }

    /// An element that meets a requirement, as the requirement names it.
    pub(crate) fn tuml_trace(&mut self) -> Result<TraceItem, Error> {
        self.trace_item()
    }

    /// The states left out: nothing to read.
    pub(crate) fn tuml_no_states(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// The words before `of` that name the element of a list. Without the
    /// `of`, the word was meant as a class (`each rOder`).
    pub(crate) fn tuml_each(&mut self, what: &'static str) -> Result<Name, Error> {
        let start = self.i;
        let name = self.tuml_short(what, &[], &[])?;
        if !matches!(self.peek(), Tok::Word(w) if w == "of") {
            self.i = start;
            self.upper("a class name")?;
        }
        Ok(name)
    }

    pub(crate) fn tuml_name_short(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.tuml_short(what, ends, follow)
    }

    pub(crate) fn tuml_words_short(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.tuml_short(what, ends, follow)
    }

    pub(crate) fn tuml_words(
        &mut self,
        what: &'static str,
        ends: &[&[End]],
        follow: &[&[End]],
    ) -> Result<Name, Error> {
        self.tuml_lower(what, ends, follow)
    }

    /// The number of a model's version, after its name.
    pub(crate) fn tuml_version(&mut self) -> Result<i64, Error> {
        let name = Ident {
            text: String::new(),
            pos: self.tokens[self.i.saturating_sub(3)].pos,
        };
        self.version(&name)
    }
}

/// Recovery.
impl Parser<'_> {
    /// Reads an object of the first rule with `read`, into `to`. Recovering, an error
    /// is kept and reading resumes at the next word at the start of a line.
    pub(crate) fn resume<T>(
        &mut self,
        read: fn(&mut Self) -> Result<T, Error>,
        to: &mut Vec<T>,
    ) -> Result<(), Error> {
        let start = self.i;
        match read(self) {
            Ok(v) => {
                self.lines.push(self.tokens[start].pos.line);
                to.push(v);
                Ok(())
            }
            Err(e) if self.recover => {
                self.errors.push(e);
                // At the end there is nothing to resume at, and what the end
                // allows stays as the error found it.
                if *self.peek() == Tok::Eof {
                    self.stopped = true;
                } else {
                    self.skip_declaration();
                }
                self.mark_skipped(start);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Reads an item of a list into `to`: `-`, then what `read` reads. Recovering,
    /// an error in it is kept and reading resumes at the next item of the
    /// list, or at the next declaration (at the end of the text there is
    /// nothing to resume at, and what the end allows stays as the error
    /// found it).
    pub(crate) fn item<T>(
        &mut self,
        read: fn(&mut Self) -> Result<T, Error>,
        to: &mut Vec<T>,
    ) -> Result<(), Error> {
        let start = self.i;
        self.dash = self.pos();
        self.punct(Tok::Dash)?;
        match read(self) {
            Ok(v) => {
                to.push(v);
                Ok(())
            }
            Err(e) if self.recover && *self.peek() != Tok::Eof => {
                self.errors.push(e);
                self.skip_item(start);
                self.mark_skipped(start);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }
}

/// The rules the grammar leaves to the model's parser.
impl Parser<'_> {
    pub(crate) fn uses_list(&mut self) -> Result<read::UsesList, Error> {
        self.uses()
    }

    pub(crate) fn attribute_type(&mut self) -> Result<read::AttributeType, Error> {
        let spec = self.type_spec()?;
        let range = self.range_with(spec.decimals.unwrap_or(0), spec.ty.text == "decimal")?;
        Ok((spec, range))
    }

    /// The type of a parameter without its name, which its object gives.
    pub(crate) fn value_type(&mut self) -> Result<ParamDecl, Error> {
        let name = Name {
            words: Vec::new(),
            pos: self.pos(),
        };
        self.param_type(name, false)
    }

    /// The type of a parameter of an operation, which may be a list.
    pub(crate) fn list_type(&mut self) -> Result<ParamDecl, Error> {
        let name = Name {
            words: Vec::new(),
            pos: self.pos(),
        };
        self.param_type(name, true)
    }

    /// What an operation gives, named `result`, where `gives` is.
    pub(crate) fn result_type(&mut self) -> Result<ParamDecl, Error> {
        let pos = self.tokens[self.i.saturating_sub(1)].pos;
        let name = Name {
            words: vec!["result".into()],
            pos,
        };
        let result = self.param_type(name, false)?;
        if result.mark.is_some() {
            return Err(Error::at(
                pos,
                "a result has the mark of its kind (\"gives email address\"): only parameters and attributes state one",
            ));
        }
        Ok(result)
    }

    /// Whether `the NAME is a Kind` comes next.
    pub(crate) fn begins_kind_test(&self) -> bool {
        self.kind_test_ahead()
    }

    pub(crate) fn kind_test(&mut self) -> Result<read::KindTest, Error> {
        self.word("the")?;
        let param = self.name("a parameter name")?;
        self.word("is")?;
        self.lower_article()?;
        Ok((param, self.upper("a kind of object")?))
    }

    pub(crate) fn case_condition(&mut self) -> Result<Expr, Error> {
        self.condition()
    }

    pub(crate) fn begins_format_length(&self) -> bool {
        self.is_word("of")
    }

    pub(crate) fn format_length(&mut self) -> Result<Bounds, Error> {
        self.text_length()
    }

    pub(crate) fn pattern(&mut self) -> Result<Pattern, Error> {
        self.pattern_sequence(false)
    }

    pub(crate) fn participant_type(&mut self) -> Result<read::ParticipantType, Error> {
        Ok((self.multiplicity()?, self.upper("a type name")?))
    }

    /// The words of a reading after `the`, to the end of its line.
    pub(crate) fn reading_words(&mut self) -> Result<Vec<String>, Error> {
        let line = self.tokens[self.i.saturating_sub(1)].pos.line;
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek()
            && self.pos().line == line
        {
            words.push(w.clone());
            self.bump();
        }
        Ok(words)
    }

    pub(crate) fn set_value(&mut self) -> Result<Expr, Error> {
        self.value()
    }

    /// Whether `the result of` comes next.
    pub(crate) fn begins_call(&self) -> bool {
        self.is_word("the") && self.is_word_at(1, "result") && self.is_word_at(2, "of")
    }

    /// `the result of OPERATION [with (ARG, …)] [or refuse]`.
    pub(crate) fn call(&mut self) -> Result<read::Call, Error> {
        for w in ["the", "result", "of"] {
            self.word(w)?;
        }
        let operation = self.name("an operation name")?;
        let mut args = Vec::new();
        if self.eat_word("with") {
            self.punct(Tok::LParen)?;
            args.push(self.value()?);
            while self.at(&Tok::Comma) {
                self.bump();
                args.push(self.value()?);
            }
            self.punct(Tok::RParen)?;
        }
        let refuse = self.eat_word("or");
        if refuse {
            self.word("refuse")?;
        }
        Ok((operation, args, refuse))
    }

    /// The attribute or element a query orders by.
    pub(crate) fn order_key(&mut self) -> Result<Name, Error> {
        self.tuml_short("an attribute name", &[], &[])
    }

    pub(crate) fn slot_values(&mut self) -> Result<Vec<Expr>, Error> {
        let mut values = vec![self.factor()?];
        while self.at(&Tok::Comma) || self.is_word("and") {
            self.bump();
            values.push(self.factor()?);
        }
        Ok(values)
    }

    /// `49`, `3, 9 and 4`: the values an example gives to a parameter.
    pub(crate) fn example_values(&mut self) -> Result<Vec<Expr>, Error> {
        self.slot_values()
    }
}

/// Reads the model of `tokens` with the parser compiled from its printing
/// grammar.
pub(crate) fn parse(tokens: &[Token]) -> Result<Document, Error> {
    crate::model_parser::read_document(&mut Parser::new(tokens, false))
}

/// Reads the model of `tokens`, recovering after an error: every error, in
/// order, and the document of what was read (`None` when its head is
/// wrong).
pub(crate) fn parse_recovering(tokens: &[Token]) -> (Option<Document>, Vec<Error>) {
    let mut p = Parser::new(tokens, true);
    match crate::model_parser::read_document(&mut p) {
        Ok(doc) => (Some(doc), p.errors),
        Err(e) => {
            p.errors.push(e);
            (None, p.errors)
        }
    }
}

/// What the parser tried at the end of `tokens`, which ends at a cursor.
pub(crate) fn expected_at_end(tokens: &[Token]) -> Vec<Expected> {
    let mut p = Parser::new(tokens, true);
    let _ = crate::model_parser::read_document(&mut p);
    p.tried(tokens.len() - 1)
}
