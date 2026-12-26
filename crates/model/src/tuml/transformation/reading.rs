//! What the parser compiled from a transformation's printing grammar calls
//! (step 56b): the self cartridge compiles
//! `model/grammar/transformation.print.ebnf` into
//! `generated/self/rust/transformation_parser.rs`, which reads the head of
//! a transformation, its derived attributes, refusals and mappings, their
//! sources and items, and calls this reader for the words of the grammar,
//! its classes of words and the rules it leaves to the transformation
//! parser (`? parsed term, condition, primary ?`: values and conditions).
//!
//! Each class of words and each rule left to the parser is read by the
//! transformation parser ([`super`]) from the same tokens, so their
//! values, positions and errors are its own; the value of a class is what
//! that parser makes of it (`the bounded class` is `boundedClass`).
//!
//! Recovering, an error in an item of a mapping is kept and reading resumes
//! at the next item, and an error elsewhere at the next derived attribute,
//! refusal or mapping: the words these begin with are the grammar's.

use std::cell::Cell;

use super::{Parser, variable};
use crate::transformation::{Derived, Item, Mapping, Refusal, Source, Term, Transformation};
use crate::transformation_parser::{
    DerivedParts, ItemParts, MappingParts, RefusalParts, SourceParts, TransformationParts,
};
use crate::tuml::Error;
use crate::tuml::lexer::{Pos, Tok, Token};

/// The classes of words the reader knows, in the order of their numbers
/// ([`class`]).
pub const CLASSES: &[&str] = &[
    "WORD",
    "NATURAL",
    "TUML_DESCRIPTION",
    "TUML_WORDS",
    "TUML_A_CLASS",
];

/// The classes that only test what is printed, and read nothing: a source
/// whose variable is not the one its class gives.
pub const TESTS: &[&str] = &["TUML_OWN_VARIABLE"];

/// The number of each class, as a compiled parser names it.
pub(crate) mod class {
    pub const WORD: usize = 0;
    pub const NATURAL: usize = 1;
    pub const TUML_DESCRIPTION: usize = 2;
    pub const TUML_WORDS: usize = 3;
    pub const TUML_A_CLASS: usize = 4;
}
use class::*;

pub(crate) use crate::tuml::syntax::reading::Slot;

/// A transformation read by a compiled parser.
pub struct Reader<'t> {
    p: Parser<'t>,
    /// The last word found by a test, with its place: read there, it is
    /// not compared again.
    found: Cell<(usize, &'static str)>,
    /// Whether to read on after an error, and the errors read on from.
    recover: bool,
    errors: Vec<Error>,
}

/// The parts of an object read, made into the object.
pub(crate) trait Made {
    type Object;
    fn made(self, r: &mut Reader, at: Pos) -> Result<Option<Self::Object>, Error>;
}

macro_rules! made {
    ($($parts:ident => $object:ident),*) => {
        $(impl Made for $parts {
            type Object = $object;
            #[inline]
            fn made(self, _: &mut Reader, _: Pos) -> Result<Option<$object>, Error> {
                Ok(Some(self.build()))
            }
        })*
    };
}

made!(
    TransformationParts => Transformation,
    DerivedParts => Derived,
    RefusalParts => Refusal,
    MappingParts => Mapping,
    ItemParts => Item
);

/// A source without a variable of its own is named by its class (`a
/// BoundedClass` is `the bounded class`).
impl Made for SourceParts {
    type Object = Source;
    fn made(mut self, _: &mut Reader, _: Pos) -> Result<Option<Source>, Error> {
        if self.variable.is_none() {
            self.variable = self.class.as_deref().map(variable);
        }
        Ok(Some(self.build()))
    }
}

impl<'t> Reader<'t> {
    fn new(tokens: &'t [Token], recover: bool) -> Self {
        Reader {
            p: Parser::new(tokens),
            found: Cell::new((usize::MAX, "")),
            recover,
            errors: Vec::new(),
        }
    }

    /// Where the next word is.
    #[inline]
    pub(crate) fn begin(&self) -> Pos {
        self.p.pos()
    }

    /// Whether the next word is `word`.
    #[inline]
    pub(crate) fn is(&self, word: &'static str) -> bool {
        let yes = self.p.is_word(word);
        if yes {
            self.found.set((self.p.i, word));
        }
        yes
    }

    /// Whether the next token is the punctuation `t`.
    #[inline]
    pub(crate) fn at(&self, t: Tok) -> bool {
        *self.p.peek() == t
    }

    /// Whether the text ends here.
    #[inline]
    pub(crate) fn at_end(&self) -> bool {
        *self.p.peek() == Tok::Eof
    }

    /// Reads `word`.
    #[inline]
    pub(crate) fn keyword(&mut self, word: &'static str) -> Result<(), Error> {
        // The same constant, found here: not compared again.
        let (at, found) = self.found.get();
        if at == self.p.i && std::ptr::eq(found, word) {
            self.p.next();
            return Ok(());
        }
        self.p.word(word)
    }

    /// Reads the punctuation `t`.
    #[inline]
    pub(crate) fn symbol(&mut self, t: Tok) -> Result<(), Error> {
        if *self.p.peek() == t {
            self.p.next();
            return Ok(());
        }
        let what = match t {
            Tok::Colon => "\":\"",
            Tok::Comma => "\",\"",
            Tok::Period => "\".\"",
            Tok::LParen => "\"(\"",
            Tok::RParen => "\")\"",
            _ => "\"-\"",
        };
        self.p.fail(what)
    }

    /// Reads the punctuation `t`, which an error calls `what`.
    #[inline]
    pub(crate) fn symbol_called(&mut self, t: Tok, what: &str) -> Result<(), Error> {
        self.p.tok(t, what)
    }

    /// Reads `word`, which an error calls `what`.
    pub(crate) fn keyword_called(&mut self, word: &'static str, what: &str) -> Result<(), Error> {
        if self.p.is_word(word) {
            self.p.next();
            return Ok(());
        }
        self.p.fail(what)
    }

    /// The error of a choice none of whose words is next.
    pub(crate) fn expected(&self, what: &str) -> Error {
        Error::at(
            self.p.pos(),
            format!("expected {what}, found {}", self.p.found()),
        )
    }

    /// Whether the next words begin a word of `class`.
    #[inline]
    pub(crate) fn starts(&self, class: usize) -> bool {
        match class {
            TUML_DESCRIPTION => matches!(self.p.peek(), Tok::Description(_)),
            WORD => self.p.is_upper(),
            NATURAL => matches!(self.p.peek(), Tok::Number(_)),
            TUML_WORDS => self.p.is_name_word(),
            TUML_A_CLASS => self.p.is_word("a") || self.p.is_word("an"),
            _ => false,
        }
    }

    /// Reads a word of `class` into `to`: its value, as the parser makes
    /// it.
    #[inline]
    pub(crate) fn word(&mut self, class: usize, to: &mut impl Slot<String>) -> Result<(), Error> {
        let p = &mut self.p;
        to.put(match class {
            WORD => p.upper()?,
            TUML_WORDS => p.name()?,
            TUML_A_CLASS => {
                p.article()?;
                p.upper()?
            }
            TUML_DESCRIPTION => match p.description() {
                Some(d) => d,
                None => return p.fail("a description"),
            },
            _ => return p.fail("a word of a class no reader knows"),
        });
        Ok(())
    }

    /// Reads a whole number of `class` into `to`.
    #[inline]
    pub(crate) fn number(&mut self, _class: usize, to: &mut impl Slot<i64>) -> Result<(), Error> {
        to.put(self.p.number()?);
        Ok(())
    }

    /// Reads a value (`term`), as the transformation parser does.
    #[inline]
    pub(crate) fn term(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.term()?);
        Ok(())
    }

    /// Reads a condition, as the transformation parser does.
    #[inline]
    pub(crate) fn condition(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.condition()?);
        Ok(())
    }

    /// Reads a value where one value is read (`primary`), as the
    /// transformation parser does.
    #[inline]
    pub(crate) fn primary(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.primary()?);
        Ok(())
    }

    /// Makes the parts of an object read at `at`.
    #[inline]
    pub(crate) fn made<T: Made>(&mut self, parts: T, at: Pos) -> Result<Option<T::Object>, Error> {
        parts.made(self, at)
    }

    /// Reads an object of the first rule with `read`. Recovering, an error
    /// is kept and reading resumes at the next line that begins with one of
    /// the words the objects `starts` with.
    #[inline]
    pub(crate) fn resume<T>(
        &mut self,
        starts: &[&str],
        read: fn(&mut Reader<'t>) -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        let begin = self.p.i;
        match read(self) {
            Err(e) => {
                self.skip(e, begin, starts)?;
                Ok(None)
            }
            read => read,
        }
    }

    /// The error of a repetition of the first rule none of whose words is
    /// next: recovering, reading resumes as after an error in an object.
    pub(crate) fn unexpected(&mut self, what: &str, starts: &[&str]) -> Result<(), Error> {
        let e = self.expected(what);
        self.skip(e, self.p.i, starts)
    }

    /// Recovering, keeps the error `e` of what began at the token `begin` and
    /// goes to the next line that begins with one of the words `starts`.
    fn skip(&mut self, e: Error, begin: usize, starts: &[&str]) -> Result<(), Error> {
        if !self.recover {
            return Err(e);
        }
        self.errors.push(e);
        while *self.p.peek() != Tok::Eof {
            let t = &self.p.toks[self.p.i];
            if self.p.i > begin
                && t.pos.column == 1
                && matches!(&t.tok, Tok::Word(w) if starts.contains(&w.as_str()))
            {
                break;
            }
            self.p.next();
        }
        Ok(())
    }

    /// Reads an item of a list into `to`: `-`, then what `read` reads.
    /// Recovering, an error in it is kept and reading resumes at the next
    /// item of the list (a `-` that begins its line at the same column) or at
    /// the next line that begins with a word at the margin.
    #[inline]
    pub(crate) fn item<T>(
        &mut self,
        read: fn(&mut Reader<'t>) -> Result<Option<T>, Error>,
        to: &mut Vec<T>,
    ) -> Result<(), Error> {
        let begin = self.p.i;
        self.symbol(Tok::Dash)?;
        match read(self) {
            Ok(Some(v)) => to.push(v),
            Ok(None) => {}
            Err(e) if self.recover => {
                self.errors.push(e);
                let column = self.p.toks[begin].pos.column;
                while *self.p.peek() != Tok::Eof {
                    let t = &self.p.toks[self.p.i];
                    let first = self.p.i > begin && self.p.toks[self.p.i - 1].pos.line < t.pos.line;
                    if first
                        && (t.tok == Tok::Dash && t.pos.column == column
                            || t.pos.column == 1 && matches!(t.tok, Tok::Word(_)))
                    {
                        break;
                    }
                    self.p.next();
                }
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// Whether a `-` begins an item here, which an error calls `what`.
    pub(crate) fn dash_called(&self, what: &str) -> Result<(), Error> {
        if self.at(Tok::Dash) {
            Ok(())
        } else {
            self.p.fail(what)
        }
    }
}

/// Reads the transformation of `tokens` with the parser compiled from its
/// printing grammar.
pub(crate) fn parse(tokens: &[Token]) -> Result<Transformation, Error> {
    let mut r = Reader::new(tokens, false);
    Ok(crate::transformation_parser::read(&mut r)?.expect("a transformation read"))
}

/// Reads the transformation of `tokens`, reading on after an error: every
/// error, in order, and what was read (`None` when its head is wrong).
pub(crate) fn parse_recovering(tokens: &[Token]) -> (Option<Transformation>, Vec<Error>) {
    let mut r = Reader::new(tokens, true);
    match crate::transformation_parser::read(&mut r) {
        Ok(t) => (t, r.errors),
        Err(e) => {
            r.errors.push(e);
            (None, r.errors)
        }
    }
}
