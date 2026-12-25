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
//! hand-written parser ([`super::parse`]) from the same tokens, so their
//! values, positions and errors are its own; the value of a class is what
//! that parser makes of it (`the bounded class` is `boundedClass`).

use std::cell::Cell;

use super::{Parser, variable};
use crate::transformation::{Derived, Item, Mapping, Refusal, Source, Term, Transformation};
use crate::transformation_parser::{
    DerivedParts, ItemParts, MappingParts, RefusalParts, SourceParts, TransformationParts,
};
use crate::tuml::Error;
use crate::tuml::lexer::{Pos, Tok, tokenize};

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
pub struct Reader {
    p: Parser,
    /// The last word found by a test, with its place: read there, it is
    /// not compared again.
    found: Cell<(usize, &'static str)>,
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

impl Reader {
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
        if self.found.get() == (self.p.i, word) {
            self.p.next();
            return Ok(());
        }
        self.p.word(word)
    }

    /// Reads the punctuation `t`.
    pub(crate) fn symbol(&mut self, t: Tok) -> Result<(), Error> {
        let what = match t {
            Tok::Colon => "\":\"",
            Tok::Comma => "\",\"",
            Tok::Period => "\".\"",
            Tok::LParen => "\"(\"",
            Tok::RParen => "\")\"",
            _ => "\"-\"",
        };
        self.p.tok(t, what)
    }

    /// The error of a choice none of whose words is next.
    pub(crate) fn expected(&self, what: &str) -> Error {
        Error::at(
            self.p.pos(),
            format!("expected {what}, found {}", self.p.found()),
        )
    }

    /// Whether the next words begin a word of `class`.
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
    pub(crate) fn number(&mut self, _class: usize, to: &mut impl Slot<i64>) -> Result<(), Error> {
        to.put(self.p.number()?);
        Ok(())
    }

    /// Reads a value (`term`), as the transformation parser does.
    pub(crate) fn term(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.term()?);
        Ok(())
    }

    /// Reads a condition, as the transformation parser does.
    pub(crate) fn condition(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.condition()?);
        Ok(())
    }

    /// Reads a value where one value is read (`primary`), as the
    /// transformation parser does.
    pub(crate) fn primary(&mut self, to: &mut impl Slot<Term>) -> Result<(), Error> {
        to.put(self.p.primary()?);
        Ok(())
    }

    /// Makes the parts of an object read at `at`.
    #[inline]
    pub(crate) fn made<T: Made>(&mut self, parts: T, at: Pos) -> Result<Option<T::Object>, Error> {
        parts.made(self, at)
    }

    /// Reads an object of the first rule with `read` (a transformation is
    /// read whole or not at all: no error is recovered from).
    #[inline]
    pub(crate) fn resume<T>(
        &mut self,
        _starts: &[&str],
        read: fn(&mut Reader) -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        read(self)
    }
}

/// Reads a transformation with the parser compiled from its printing
/// grammar.
pub fn read(text: &str) -> Result<Transformation, Error> {
    let mut r = Reader {
        p: Parser {
            toks: tokenize(text)?,
            i: 0,
        },
        found: Cell::new((usize::MAX, "")),
    };
    Ok(crate::transformation_parser::read(&mut r)?.expect("a transformation read"))
}
