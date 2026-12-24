//! What a parser compiled from a printing grammar calls (step 56b): the
//! self cartridge compiles `model/grammar/patch.print.ebnf` into
//! `generated/self/rust/patch_parser.rs`, which reads the head and the
//! operations of a patch, and calls this reader for the words of the
//! grammar and for its classes of words.
//!
//! A class of words is a part of the model language: the model's own
//! parser reads it, here, from the same tokens, so its errors, positions
//! and what it expected are the model parser's. Its value is the text as
//! written (a span of the patch, each line after the first without the
//! margin of the first), or for a description its text. What the model
//! parser made of each part is kept too, and each operation made becomes
//! the operation the model's patching applies.

use std::cell::Cell;

use super::{Decl, Ident, MachineItem, Name, Op, Parser, Patch as Syntax, TypeItem, is_upper};
use crate::patches::{Operation, Patch};
use crate::tuml::Error;
use crate::tuml::lexer::{self, Pos, Tok, Token};

/// The classes of words a reader knows, each a part of the model
/// language, in the order of their numbers ([`class`]).
pub const CLASSES: &[&str] = &[
    "TUML_MODEL",
    "TUML_VERSION",
    "TUML_DESCRIPTION",
    "TUML_ELEMENT",
    "TUML_OPERATION",
    "TUML_QUERY",
    "TUML_REQUIREMENT",
    "TUML_DECLARATION",
    "TUML_MACHINE",
    "TUML_INSTANCE",
    "TUML_TYPE",
    "TUML_MACHINE_ITEM",
    "TUML_SLOT",
    "TUML_TYPE_ITEM",
];

/// The number of each class, as a compiled parser names it.
pub(crate) mod class {
    pub const TUML_MODEL: usize = 0;
    pub const TUML_VERSION: usize = 1;
    pub const TUML_DESCRIPTION: usize = 2;
    pub const TUML_ELEMENT: usize = 3;
    pub const TUML_OPERATION: usize = 4;
    pub const TUML_QUERY: usize = 5;
    pub const TUML_REQUIREMENT: usize = 6;
    pub const TUML_DECLARATION: usize = 7;
    pub const TUML_MACHINE: usize = 8;
    pub const TUML_INSTANCE: usize = 9;
    pub const TUML_TYPE: usize = 10;
    pub const TUML_MACHINE_ITEM: usize = 11;
    pub const TUML_SLOT: usize = 12;
    pub const TUML_TYPE_ITEM: usize = 13;
}
use class::*;

/// A class of words read: where it starts and where the next word starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub class: &'static str,
    pub start: Pos,
    pub end: Pos,
}

/// What the model parser made of the parts of the operation being read.
#[derive(Default)]
struct Parts {
    decls: Vec<Decl>,
    idents: Vec<Ident>,
    names: Vec<Name>,
    requirement: Option<(String, Pos)>,
    machine: Option<(Ident, Ident)>,
    instance: Option<Ident>,
    ty: Option<Ident>,
    machine_items: Vec<MachineItem>,
    type_items: Vec<TypeItem>,
}

/// A text read by a compiled parser.
pub struct Reader<'t> {
    p: Parser<'t>,
    text: &'t str,
    /// Whether values are the texts as written (else only descriptions;
    /// the rest is read for the model's patching alone).
    texts: bool,
    /// Where each line of the text starts, when texts are made.
    lines: Vec<usize>,
    spans: Vec<Span>,
    /// The model the patch is for: where a version too large is said.
    head: Option<Ident>,
    parts: Parts,
    ops: Vec<Op>,
    /// The last words found by a test, with their places: reading one
    /// of them adds nothing to what was tried there, so it is not tried
    /// again.
    found: Cell<[(usize, &'static str); 2]>,
}

/// What an object read checks once it is made.
pub(crate) trait Made {
    fn made(&self, _r: &mut Reader, _at: Pos) -> Result<(), Error> {
        Ok(())
    }
}

impl Made for Patch {}

/// An operation made: the operation the model's patching applies, made
/// of what the model parser read, and `Change:` only of instances.
impl Made for Operation {
    fn made(&self, r: &mut Reader, at: Pos) -> Result<(), Error> {
        let parts = &mut r.parts;
        let take = std::mem::take::<Vec<Decl>>;
        let op = match self {
            Operation::Addition { .. } => Op::Add(take(&mut parts.decls)),
            Operation::Replacement { .. } => Op::Replace(take(&mut parts.decls)),
            Operation::Change { .. } => {
                if !parts.decls.iter().all(|d| matches!(d, Decl::Instance(_))) {
                    return Err(Error::at(
                        at,
                        "\"Change:\" sets values of instances; use \"Replace:\" for other elements",
                    ));
                }
                Op::Change(take(&mut parts.decls))
            }
            Operation::Use { .. } => Op::Use(std::mem::take(&mut parts.idents)),
            Operation::Move { description, .. } => {
                let mut names = std::mem::take(&mut parts.idents);
                let to = names.pop().expect("a destination read");
                Op::Move {
                    names,
                    to,
                    description: description.clone(),
                }
            }
            Operation::Removal { what, .. } => match what.as_deref() {
                Some("operation") => Op::RemoveOperation(parts.names.pop().expect("a name read")),
                Some("query") => Op::RemoveQuery(parts.names.pop().expect("a name read")),
                Some(_) => {
                    let (name, pos) = parts.requirement.take().expect("a requirement read");
                    Op::RemoveRequirement(name, pos)
                }
                None => Op::RemoveElement(parts.idents.pop().expect("a name read")),
            },
            Operation::RemovalOfItems { .. } => {
                if let Some((machine, context)) = parts.machine.take() {
                    Op::RemoveFromMachine {
                        machine,
                        context,
                        items: std::mem::take(&mut parts.machine_items),
                    }
                } else if let Some(instance) = parts.instance.take() {
                    Op::RemoveFromInstance {
                        instance,
                        slots: std::mem::take(&mut parts.names),
                    }
                } else {
                    Op::RemoveFromType {
                        ty: parts.ty.take().expect("a type read"),
                        items: std::mem::take(&mut parts.type_items),
                    }
                }
            }
        };
        r.ops.push(op);
        Ok(())
    }
}

fn punctuation(word: &str) -> Option<(Tok, &'static str)> {
    Some(match word {
        ":" => (Tok::Colon, ":"),
        "," => (Tok::Comma, ","),
        "." => (Tok::Period, "."),
        "(" => (Tok::LParen, "("),
        ")" => (Tok::RParen, ")"),
        "-" => (Tok::Dash, "-"),
        _ => return None,
    })
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, tokens: &'t [Token], texts: bool) -> Self {
        let lines = if texts {
            std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        } else {
            Vec::new()
        };
        Reader {
            p: Parser::new(tokens, false),
            text,
            texts,
            lines,
            spans: Vec::new(),
            head: None,
            parts: Parts::default(),
            ops: Vec::new(),
            found: Cell::new([(usize::MAX, ""); 2]),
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
        match punctuation(word) {
            Some((t, _)) => self.p.at(&t),
            None => self.p.is_word(word) && self.found(self.p.i, word),
        }
    }

    /// Whether the word `k` after the next is `word`.
    #[inline]
    pub(crate) fn is_at(&self, k: usize, word: &'static str) -> bool {
        match punctuation(word) {
            Some((t, s)) => {
                self.p.probe(self.p.i + k, super::Expected::Symbol(s));
                *self.p.peek_at(k) == t
            }
            None => self.p.is_word_at(k, word) && self.found(self.p.i + k, word),
        }
    }

    /// Notes that a test found `word` at token `at`.
    fn found(&self, at: usize, word: &'static str) -> bool {
        let [_, last] = self.found.get();
        self.found.set([last, (at, word)]);
        true
    }

    /// Whether the text ends here.
    #[inline]
    pub(crate) fn at_end(&self) -> bool {
        self.p.at(&Tok::Eof)
    }

    /// Reads `word`. A word a test found there was tried there already.
    #[inline]
    pub(crate) fn keyword(&mut self, word: &'static str) -> Result<(), Error> {
        if self.found.get().contains(&(self.p.i, word)) {
            self.p.bump();
            return Ok(());
        }
        match punctuation(word) {
            Some((t, _)) => self.p.punct(t),
            None => self.p.word(word),
        }
    }

    /// The error of a choice none of whose words is next.
    pub(crate) fn expected(&self, what: &str) -> Error {
        self.p.error_value(what)
    }

    /// Whether the next words begin a word of `class`, as the model
    /// parser tells.
    #[inline]
    pub(crate) fn starts(&self, class: usize) -> bool {
        match class {
            TUML_DESCRIPTION => matches!(self.p.peek(), Tok::Description(_)),
            TUML_DECLARATION => self.p.starts_declaration(),
            TUML_MACHINE => self.p.is_word("state"),
            TUML_MODEL | TUML_ELEMENT | TUML_INSTANCE => {
                matches!(self.p.peek(), Tok::Word(w) if is_upper(w))
            }
            _ => false,
        }
    }

    /// Reads a word of `class`: its text as written.
    pub(crate) fn word(&mut self, class: usize) -> Result<String, Error> {
        let start = self.p.pos();
        self.read(class)?;
        if class == TUML_DESCRIPTION {
            let Tok::Description(text) = &self.p.tokens[self.p.i - 1].tok else {
                unreachable!("a description read")
            };
            return Ok(text.clone());
        }
        if !self.texts {
            return Ok(String::new());
        }
        let end = self.p.pos();
        self.spans.push(Span {
            class: CLASSES[class],
            start,
            end,
        });
        Ok(self.written(start, end))
    }

    /// Reads a whole number of `class`.
    pub(crate) fn number(&mut self, class: usize) -> Result<i64, Error> {
        let start = self.p.pos();
        let n = match (class, &self.head) {
            (TUML_VERSION, Some(head)) => self.p.version(&head.clone())?,
            _ => self.p.error("a whole number")?,
        };
        if self.texts {
            let end = self.p.pos();
            self.spans.push(Span {
                class: CLASSES[class],
                start,
                end,
            });
        }
        Ok(n)
    }

    /// Checks an object read, made at `at`.
    #[inline]
    pub(crate) fn made<T: Made>(&mut self, v: &T, at: Pos) -> Result<(), Error> {
        v.made(self, at)
    }

    /// Reads a part of the model language with the model's parser.
    fn read(&mut self, class: usize) -> Result<(), Error> {
        let (p, parts) = (&mut self.p, &mut self.parts);
        match class {
            TUML_MODEL => {
                let id = p.upper("a model name")?;
                match self.head {
                    None => self.head = Some(id),
                    Some(_) => parts.idents.push(id),
                }
            }
            TUML_DESCRIPTION => {
                if p.description().is_none() {
                    return p.error("a description (\">\")");
                }
            }
            TUML_ELEMENT => parts
                .idents
                .push(p.upper("the name of a class, enumeration or association")?),
            TUML_OPERATION => parts.names.push(p.name("an operation name")?),
            TUML_QUERY => parts.names.push(p.name("a query name")?),
            TUML_REQUIREMENT => {
                let pos = p.pos();
                parts.requirement = Some((p.requirement_name()?, pos));
            }
            TUML_DECLARATION => parts.decls.push(p.declaration_in(false)?),
            TUML_MACHINE => {
                p.word("state")?;
                p.word("machine")?;
                let machine = p.upper("a state machine name")?;
                p.word("for")?;
                p.lower_article()?;
                parts.machine = Some((machine, p.upper("a type name")?));
            }
            TUML_INSTANCE => parts.instance = Some(p.upper("the name of an instance")?),
            TUML_TYPE => {
                p.lower_article()?;
                parts.ty = Some(p.upper("a type name")?);
            }
            TUML_MACHINE_ITEM => parts.machine_items.push(p.machine_item()?),
            TUML_SLOT => parts
                .names
                .push(p.name("an attribute or the end of an association")?),
            TUML_TYPE_ITEM => parts.type_items.push(p.type_item()?),
            _ => return p.error("a word of a class no reader knows"),
        }
        Ok(())
    }

    /// Where `pos` is in the text.
    fn offset(&self, pos: Pos) -> usize {
        let Some(&line) = self.lines.get(pos.line as usize - 1) else {
            return self.text.len();
        };
        self.text[line..]
            .char_indices()
            .nth(pos.column as usize - 1)
            .map_or(self.text.len(), |(i, _)| line + i)
    }

    /// The text from `start` to `end` as written, without the spaces
    /// after it, and each line after the first without the margin of the
    /// first (as a printing grammar writes a word of several lines).
    fn written(&self, start: Pos, end: Pos) -> String {
        let (a, b) = (self.offset(start), self.offset(end));
        let text = self.text[a..b].trim_end();
        if !text.contains('\n') {
            return text.to_string();
        }
        let line = self.lines[start.line as usize - 1];
        let margin = self.text[line..a].len() - self.text[line..a].trim_start().len();
        let mut out = String::with_capacity(text.len());
        for (n, l) in text.split('\n').enumerate() {
            if n > 0 {
                out.push('\n');
                let spaces = l.len() - l.trim_start_matches(' ').len();
                out.push_str(&l[spaces.min(margin)..]);
            } else {
                out.push_str(l);
            }
        }
        out
    }

    /// The patch the model's patching applies.
    fn syntax(&mut self, version: i64, description: Option<String>) -> Syntax {
        Syntax {
            model: self.head.take().expect("the model's name read"),
            version,
            description,
            ops: std::mem::take(&mut self.ops),
        }
    }
}

/// A patch read by the parser compiled from its printing grammar: as
/// written, the span of each class of words read, and as the model's
/// patching applies it.
pub struct Read {
    pub patch: Patch,
    pub spans: Vec<Span>,
    pub syntax: Syntax,
}

/// Reads a patch with the parser compiled from its printing grammar.
pub fn read(text: &str) -> Result<Read, Error> {
    let tokens = lexer::tokenize_in(text, true)?;
    let mut r = Reader::new(text, &tokens, true);
    let patch = crate::patch_parser::read(&mut r)?;
    let syntax = r.syntax(patch.version, patch.description.clone());
    Ok(Read {
        patch,
        spans: r.spans,
        syntax,
    })
}

/// Reads a patch with the parser compiled from its printing grammar, as
/// the model's patching applies it (without the texts).
pub fn syntax(text: &str) -> Result<Syntax, Error> {
    read_tokens(text, &lexer::tokenize_in(text, true)?)
}

pub(crate) fn read_tokens(text: &str, tokens: &[Token]) -> Result<Syntax, Error> {
    let mut r = Reader::new(text, tokens, false);
    let patch = crate::patch_parser::read(&mut r)?;
    Ok(r.syntax(patch.version, patch.description))
}

/// Reads a patch with the hand-written parser (the oracle of [`read`]).
pub fn by_hand(text: &str) -> Result<Syntax, Error> {
    super::parse_patch(&lexer::tokenize_in(text, true)?)
}
