//! What the parsers of questions and of answers call (step 55): the self
//! cartridge compiles `model/grammar/question.print.ebnf` and
//! `model/grammar/answer.print.ebnf` into
//! `generated/self/rust/question_parser.rs` and `answer_parser.rs`, which
//! decide from the next words what the grammar wrote, and call this reader
//! for the words and for its classes of words.
//!
//! A condition is the model's language: the model's parser reads it, here,
//! from the same tokens, so what it accepts, its errors and what it expects
//! are the language's. Its text is kept in the question, and its syntax
//! beside it, for the resolver (`crate::tuml::question`).

use super::{Expected, Expr, Parser, is_name_word, is_upper};
use crate::answer_parser::{AnswerParts, FindingParts, QuoteParts};
use crate::answers::{Answer, Finding, Quote};
use crate::question_parser::{QuestionParts, SettingParts};
use crate::questions::{Question, Setting};
use crate::tuml::Error;
use crate::tuml::lexer::{self, Pos, Tok, Token};

pub(crate) use super::reading::Slot;

/// The classes of words of questions and answers, in the order of their
/// numbers ([`class`]).
pub const CLASSES: &[&str] = &[
    "TUML_CLASS",
    "TUML_A_CLASS",
    "TUML_INSTANCE",
    "TUML_NAME",
    "TUML_QUOTED",
    "TUML_STRING",
    "TUML_VALUE",
    "TUML_NUMBER",
    "TUML_CONDITION",
    "TUML_DESCRIPTION",
];

/// The classes of one word, which a decision may look past.
pub const AHEAD: &[&str] = &["TUML_CLASS", "TUML_INSTANCE"];

/// The most words a choice looks ahead (`Is it true that`, `Is it true of`).
pub const LOOKAHEAD: usize = 4;

/// The number of each class, as a compiled parser names it.
pub(crate) mod class {
    pub const TUML_CLASS: usize = 0;
    pub const TUML_A_CLASS: usize = 1;
    pub const TUML_INSTANCE: usize = 2;
    pub const TUML_NAME: usize = 3;
    pub const TUML_QUOTED: usize = 4;
    pub const TUML_STRING: usize = 5;
    pub const TUML_VALUE: usize = 6;
    pub const TUML_NUMBER: usize = 7;
    pub const TUML_CONDITION: usize = 8;
    pub const TUML_DESCRIPTION: usize = 9;
}
use class::*;

/// Where a class of words was read, for errors about the name there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub class: &'static str,
    /// The words read, without their article or quotes.
    pub text: String,
    pub pos: Pos,
}

/// A question or an answer read by its compiled parser.
pub struct Reader<'t> {
    p: Parser<'t>,
    text: &'t str,
    spans: Vec<Span>,
    condition: Option<Expr>,
}

/// The parts of an object read, made into it.
pub(crate) trait Made {
    type Object;
    fn made(self) -> Self::Object;
}

macro_rules! made {
    ($($parts:ident => $object:ident),*) => { $(
        impl Made for $parts {
            type Object = $object;
            fn made(self) -> $object {
                self.build()
            }
        }
    )* };
}
made!(QuestionParts => Question, SettingParts => Setting, AnswerParts => Answer,
      FindingParts => Finding, QuoteParts => Quote);

impl<'t> Reader<'t> {
    fn new(text: &'t str, tokens: &'t [Token]) -> Self {
        Reader {
            p: Parser::new(tokens, false),
            text,
            spans: Vec::new(),
            condition: None,
        }
    }

    pub(crate) fn begin(&self) -> Pos {
        self.p.pos()
    }

    pub(crate) fn is(&self, word: &'static str) -> bool {
        self.p.is_word(word)
    }

    pub(crate) fn at(&self, t: Tok) -> bool {
        self.p.at(&t)
    }

    /// Whether the token `k` after the next is `t`.
    pub(crate) fn at_ahead(&self, k: usize, t: Tok) -> bool {
        self.p.at_ahead(k, &t)
    }

    /// Whether the word `k` after the next is `word`.
    pub(crate) fn is_at(&self, k: usize, word: &'static str) -> bool {
        self.p.is_word_at(k, word)
    }

    pub(crate) fn keyword(&mut self, word: &'static str) -> Result<(), Error> {
        self.p.word(word)
    }

    pub(crate) fn symbol(&mut self, t: Tok) -> Result<(), Error> {
        self.p.punct(t)
    }

    /// Reads an item of a list into `to`: `-`, then what `read` reads. An
    /// answer is read whole or not at all: an error in an item ends it.
    pub(crate) fn item<T>(
        &mut self,
        read: fn(&mut Self) -> Result<Option<T>, Error>,
        to: &mut Vec<T>,
    ) -> Result<(), Error> {
        self.symbol(Tok::Dash)?;
        to.extend(read(self)?);
        Ok(())
    }

    pub(crate) fn expected(&self, what: &str) -> Error {
        self.p.error_value(what)
    }

    /// The error of a choice decided by the word `k` after the next.
    pub(crate) fn expected_at(&mut self, k: usize, what: &str) -> Error {
        for _ in 0..k {
            self.p.bump();
        }
        self.p.error_value(what)
    }

    pub(crate) fn starts(&self, class: usize) -> bool {
        self.starts_at(0, class)
    }

    /// Whether the word `k` after the next begins one of `class`.
    pub(crate) fn starts_at(&self, k: usize, class: usize) -> bool {
        let tok = self.p.peek_at(k);
        match class {
            TUML_CLASS | TUML_INSTANCE => matches!(tok, Tok::Word(w) if is_upper(w)),
            TUML_A_CLASS => matches!(tok, Tok::Word(w) if w == "a" || w == "an"),
            TUML_NAME => matches!(tok, Tok::Word(w) if is_name_word(w)),
            TUML_QUOTED | TUML_STRING => matches!(tok, Tok::Str(_)),
            TUML_NUMBER => matches!(tok, Tok::Number(_)),
            TUML_DESCRIPTION => matches!(tok, Tok::Description(_)),
            _ => false,
        }
    }

    /// Reads a word of `class` into `to`: a class without its article, a
    /// name in quotes without them, a condition or a value as written.
    pub(crate) fn word(&mut self, class: usize, to: &mut impl Slot<String>) -> Result<(), Error> {
        let mut pos = self.p.pos();
        let text = match class {
            TUML_CLASS => self.p.upper("a class name")?.text,
            TUML_INSTANCE => self.p.upper("a name")?.text,
            TUML_A_CLASS => {
                self.p.lower_article()?;
                pos = self.p.pos();
                self.p.upper("a class name")?.text
            }
            TUML_NAME => self.name()?,
            TUML_QUOTED | TUML_STRING => match self.p.peek().clone() {
                Tok::Str(s) => {
                    self.p.bump();
                    s
                }
                _ => return self.p.error("a text in quotes"),
            },
            TUML_VALUE => {
                self.p.eat_word("negative");
                match self.p.peek() {
                    Tok::Number(_) | Tok::Str(_) => {}
                    Tok::Word(w) if is_upper(w) || w == "true" || w == "false" => {}
                    _ => {
                        return self
                            .p
                            .error("a number, true, false, a text in quotes or a name");
                    }
                }
                self.p.bump();
                self.written(pos)
            }
            TUML_CONDITION => {
                self.condition = Some(self.p.condition()?);
                self.written(pos)
            }
            TUML_DESCRIPTION => match self.p.description() {
                Some(d) => d,
                None => return self.p.error("lines after \">\""),
            },
            _ => return self.p.error("a word"),
        };
        self.spans.push(Span {
            class: CLASSES[class],
            text: text.clone(),
            pos,
        });
        to.put(text);
        Ok(())
    }

    /// Lowercase words, up to a word of the language, `of` and an article,
    /// or the last word before the question mark (`the rate used?`).
    fn name(&mut self) -> Result<String, Error> {
        let mut words: Vec<String> = Vec::new();
        self.p.probe(self.p.i, super::Probe::Name("a name"));
        while let Tok::Word(w) = self.p.peek() {
            let next = |x: &str| matches!(self.p.peek_at(1), Tok::Word(n) if n == x);
            if !is_name_word(w)
                || !words.is_empty()
                    && (w == "of" && (next("a") || next("an")) || w == "used" && next("?"))
            {
                break;
            }
            words.push(w.clone());
            self.p.bump();
        }
        if words.is_empty() {
            return Err(self.p.reserved_in_name("a name"));
        }
        Ok(words.join(" "))
    }

    pub(crate) fn number(&mut self, _class: usize, to: &mut impl Slot<i64>) -> Result<(), Error> {
        let Tok::Number(n) = self.p.peek() else {
            return self.p.error("a whole number");
        };
        let Ok(n) = n.parse() else {
            return self.p.error("a whole number");
        };
        self.p.bump();
        to.put(n);
        Ok(())
    }

    pub(crate) fn made<T: Made>(&mut self, parts: T, _at: Pos) -> Result<Option<T::Object>, Error> {
        Ok(Some(parts.made()))
    }

    pub(crate) fn resume<T>(
        &mut self,
        _starts: &[&str],
        read: fn(&mut Reader<'t>) -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        read(self)
    }

    /// The text from `start` to the next token, as written.
    fn written(&self, start: Pos) -> String {
        let at = |p: Pos| {
            let line: usize = self
                .text
                .split_inclusive('\n')
                .take(p.line as usize - 1)
                .map(str::len)
                .sum();
            self.text[line..]
                .char_indices()
                .nth(p.column as usize - 1)
                .map_or(self.text.len(), |(i, _)| line + i)
        };
        self.text[at(start)..at(self.p.pos())]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn end(&self) -> Result<(), Error> {
        match self.p.peek() {
            Tok::Eof => Ok(()),
            _ => self.p.error("the end of the text"),
        }
    }
}

/// A question read: the question, where its parts are, and its condition
/// as the model's parser read it.
#[derive(Debug, Clone)]
pub struct Read {
    pub question: Question,
    pub spans: Vec<Span>,
    pub(crate) condition: Option<Expr>,
}

/// The tokens of a question: those of the language, then its question mark,
/// a word of its own.
fn question_tokens(text: &str) -> Result<Vec<Token>, Error> {
    let trimmed = text.trim_end();
    let (body, mark) = match trimmed.strip_suffix('?') {
        Some(b) => (b, true),
        None => (trimmed, false),
    };
    let mut tokens = lexer::tokenize_in(body, true)?;
    if mark && let Some(end) = tokens.pop() {
        tokens.push(Token {
            tok: Tok::Word("?".into()),
            pos: end.pos,
        });
        tokens.push(Token {
            tok: Tok::Eof,
            pos: Pos {
                column: end.pos.column + 1,
                ..end.pos
            },
        });
    }
    Ok(tokens)
}

/// Reads a question with the parser compiled from its printing grammar.
pub fn question(text: &str) -> Result<Read, Error> {
    let tokens = question_tokens(text)?;
    let mut r = Reader::new(text, &tokens);
    let question = crate::question_parser::read(&mut r)?.expect("a question made");
    r.end()?;
    Ok(Read {
        question,
        spans: r.spans,
        condition: r.condition,
    })
}

/// What a question may go on with after `text`.
pub fn question_goes_on(text: &str) -> Vec<Expected> {
    let Ok(tokens) = question_tokens(text) else {
        return Vec::new();
    };
    let mut r = Reader::new(text, &tokens);
    let _ = crate::question_parser::read(&mut r);
    r.p.tried(tokens.len() - 1)
}

/// Reads an answer back, with the parser compiled from its grammar.
pub fn answer(text: &str) -> Result<Answer, Error> {
    let tokens = lexer::tokenize(text)?;
    let mut r = Reader::new(text, &tokens);
    let answer = crate::answer_parser::read(&mut r)?.expect("an answer made");
    r.end()?;
    Ok(answer)
}
