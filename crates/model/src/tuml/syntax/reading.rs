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
//! parser made of each part is kept too, and the parts of each operation
//! read become the operation the model's patching applies: the patch is
//! read straight into that syntax, and the Patches metamodel is made only
//! when the texts are asked for.

use std::cell::Cell;

use super::{
    Decl, ExamplesOf, Expected, Ident, MachineItem, Name, Op, Parser, Patch as Syntax, TypeItem,
    is_upper,
};
use crate::patch_parser::{OperationKind, OperationParts, PatchParts};
use crate::patches::{Operation, Patch, Refusal};
use crate::refusal_parser::RefusalParts;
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
    "TUML_SCENARIO",
    "TUML_EXAMPLES",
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
    pub const TUML_SCENARIO: usize = 14;
    pub const TUML_EXAMPLES: usize = 15;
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
    scenario: Option<(String, Pos)>,
    examples: Option<ExamplesOf>,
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
    /// The patch read, as the model's patching applies it.
    syntax: Option<Syntax>,
    /// The last words found by a test, with their places: reading one
    /// of them adds nothing to what was tried there, so it is not tried
    /// again.
    found: Cell<[(usize, &'static str); 2]>,
}

/// Where a value read goes: the part of an object it sets, or an item
/// it adds; `()` when the grammar keeps no value.
pub(crate) trait Slot<T> {
    fn put(&mut self, v: T);
}

impl<T> Slot<T> for Option<T> {
    #[inline]
    fn put(&mut self, v: T) {
        *self = Some(v);
    }
}

impl<T> Slot<T> for Vec<T> {
    #[inline]
    fn put(&mut self, v: T) {
        self.push(v);
    }
}

impl<T> Slot<T> for () {
    #[inline]
    fn put(&mut self, _: T) {}
}

/// The parts of an object read, made into what the reader keeps of it:
/// the object itself when the texts are asked for.
pub(crate) trait Made {
    type Object;
    fn made(self, r: &mut Reader, at: Pos) -> Result<Option<Self::Object>, Error>;
}

/// A patch read: its head, as the model's patching applies it.
impl Made for PatchParts {
    type Object = Patch;
    fn made(self, r: &mut Reader, _at: Pos) -> Result<Option<Patch>, Error> {
        r.syntax = Some(Syntax {
            model: r.head.take().expect("the model's name read"),
            version: self.version.unwrap_or_default(),
            description: self.description.clone(),
            ops: std::mem::take(&mut r.ops),
        });
        Ok(r.texts.then(|| self.build()))
    }
}

/// An operation read: the operation the model's patching applies, made
/// of what the model parser read, and `Change:` only of instances.
impl Made for OperationParts {
    type Object = Operation;
    fn made(self, r: &mut Reader, at: Pos) -> Result<Option<Operation>, Error> {
        let parts = &mut r.parts;
        let take = std::mem::take::<Vec<Decl>>;
        let op = match self.kind.expect("every alternative chooses a kind") {
            OperationKind::Addition => Op::Add(take(&mut parts.decls)),
            OperationKind::Replacement => Op::Replace(take(&mut parts.decls)),
            OperationKind::Change => {
                if !parts.decls.iter().all(|d| matches!(d, Decl::Instance(_))) {
                    return Err(Error::at(
                        at,
                        "\"Change:\" sets values of instances; use \"Replace:\" for other elements",
                    ));
                }
                Op::Change(take(&mut parts.decls))
            }
            OperationKind::Original => Op::Original(take(&mut parts.decls)),
            OperationKind::Use => Op::Use(std::mem::take(&mut parts.idents)),
            OperationKind::Move => {
                let mut names = std::mem::take(&mut parts.idents);
                let to = names.pop().expect("a destination read");
                Op::Move {
                    names,
                    to,
                    description: self.description.clone(),
                }
            }
            OperationKind::Removal => match self.what.as_deref() {
                Some("operation") => Op::RemoveOperation(parts.names.pop().expect("a name read")),
                Some("query") => Op::RemoveQuery(parts.names.pop().expect("a name read")),
                Some("examples") => {
                    Op::RemoveExamples(parts.examples.take().expect("examples read"))
                }
                Some("scenario") => {
                    let (name, pos) = parts.scenario.take().expect("a scenario read");
                    Op::RemoveScenario(name, pos)
                }
                Some(_) => {
                    let (name, pos) = parts.requirement.take().expect("a requirement read");
                    Op::RemoveRequirement(name, pos)
                }
                None => Op::RemoveElement(parts.idents.pop().expect("a name read")),
            },
            OperationKind::RemovalOfItems => {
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
        Ok(r.texts.then(|| self.build()))
    }
}

/// A refusal read (step 63b). Its reason is never blank: the lexer refuses
/// a description without text.
impl Made for RefusalParts {
    type Object = Refusal;
    fn made(self, _r: &mut Reader, _at: Pos) -> Result<Option<Refusal>, Error> {
        Ok(Some(self.build()))
    }
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, tokens: &'t [Token], texts: bool, recover: bool) -> Self {
        let lines = if texts {
            std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        } else {
            Vec::new()
        };
        let mut p = Parser::new(tokens, recover);
        // Its declarations may leave out what they do not change.
        p.full = false;
        Reader {
            p,
            text,
            texts,
            lines,
            spans: Vec::new(),
            head: None,
            parts: Parts::default(),
            ops: Vec::new(),
            syntax: None,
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
        self.p.is_word(word) && self.found(self.p.i, word)
    }

    /// Whether the next token is the punctuation `t`.
    #[inline]
    pub(crate) fn at(&self, t: Tok) -> bool {
        self.p.at(&t)
    }

    /// Whether the word `k` after the next is `word`.
    #[inline]
    pub(crate) fn is_at(&self, k: usize, word: &'static str) -> bool {
        self.p.is_word_at(k, word) && self.found(self.p.i + k, word)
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
        self.p.word(word)
    }

    /// Reads the punctuation `t`.
    #[inline]
    pub(crate) fn symbol(&mut self, t: Tok) -> Result<(), Error> {
        self.p.punct(t)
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

    /// Reads a word of `class` into `to`: its text as written, when the
    /// texts are asked for (a description's text always).
    #[inline]
    pub(crate) fn word(&mut self, class: usize, to: &mut impl Slot<String>) -> Result<(), Error> {
        let start = self.p.pos();
        self.read(class)?;
        if class == TUML_DESCRIPTION {
            let Tok::Description(text) = &self.p.tokens[self.p.i - 1].tok else {
                unreachable!("a description read")
            };
            to.put(text.clone());
            return Ok(());
        }
        if !self.texts {
            return Ok(());
        }
        let end = self.p.pos();
        self.spans.push(Span {
            class: CLASSES[class],
            start,
            end,
        });
        to.put(self.written(start, end));
        Ok(())
    }

    /// Reads a whole number of `class` into `to`.
    pub(crate) fn number(&mut self, class: usize, to: &mut impl Slot<i64>) -> Result<(), Error> {
        let start = self.p.pos();
        let n = match (class, &self.head) {
            (TUML_VERSION, Some(head)) => self.p.version(head)?,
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
        to.put(n);
        Ok(())
    }

    /// Makes the parts of an object read at `at`.
    #[inline]
    pub(crate) fn made<T: Made>(&mut self, parts: T, at: Pos) -> Result<Option<T::Object>, Error> {
        parts.made(self, at)
    }

    /// Reads an object of the first rule with `read`. Recovering, an
    /// error is kept and reading resumes at the next line that begins with
    /// one of the words the object `starts` with (the lines skipped noted
    /// on the error).
    #[inline]
    pub(crate) fn resume<T>(
        &mut self,
        starts: &[&str],
        read: fn(&mut Reader<'t>) -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        let begin = self.p.i;
        match read(self) {
            Err(e) if self.p.recover => {
                self.p.errors.push(e);
                while *self.p.peek() != Tok::Eof {
                    let t = &self.p.tokens[self.p.i];
                    if self.p.i > begin
                        && t.pos.column == 1
                        && matches!(&t.tok, Tok::Word(w) if starts.contains(&w.as_str()))
                    {
                        break;
                    }
                    self.p.bump();
                }
                self.p.mark_skipped(begin);
                // What was read of the object is left.
                self.parts = Parts::default();
                Ok(None)
            }
            r => r,
        }
    }

    /// Reads a part of the model language with the model's parser.
    #[inline(always)]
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
                // Its text is taken from the token where it is kept.
                if !matches!(p.peek(), Tok::Description(_)) {
                    return p.error("a description (\">\")");
                }
                p.bump();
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
            TUML_SCENARIO => {
                parts.scenario = Some(p.tuml_quoted_words("the scenario name in quotes")?);
            }
            TUML_EXAMPLES => parts.examples = Some(p.examples_of()?),
            TUML_DECLARATION => {
                // Most operations have one declaration: room for one
                // first, as a declaration is large.
                if parts.decls.capacity() == 0 {
                    parts.decls.reserve_exact(1);
                }
                parts.decls.push(crate::model_parser::read_block(p)?);
            }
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
}

/// A patch read by the parser compiled from its printing grammar: as
/// written, the span of each class of words read, and as the model's
/// patching applies it.
pub struct Read {
    pub patch: Patch,
    pub spans: Vec<Span>,
    pub syntax: Syntax,
}

/// Reads a patch with the parser compiled from its printing grammar: as
/// written, the span of each class of words read, and as the model's
/// patching applies it.
pub fn read(text: &str) -> Result<Read, Error> {
    let tokens = lexer::tokenize_in(text, true)?;
    let mut r = Reader::new(text, &tokens, true, false);
    let patch = crate::patch_parser::read(&mut r)?.expect("the texts asked for");
    Ok(Read {
        patch,
        spans: r.spans,
        syntax: r.syntax.expect("a patch read"),
    })
}

/// Reads the refusal of `tokens`, those of `text` (step 63b), with the
/// parser compiled from `model/grammar/refusal.print.ebnf`.
pub(crate) fn refusal(text: &str, tokens: &[Token]) -> Result<Refusal, Error> {
    let mut r = Reader::new(text, tokens, true, false);
    let refusal = crate::refusal_parser::read(&mut r)?.expect("a refusal is always made");
    if !r.at_end() {
        return r.p.error("the end of the refusal");
    }
    Ok(refusal)
}

/// What the parser of refusals tried at the end of `tokens`.
pub(crate) fn refusal_goes_on(tokens: &[Token]) -> Vec<Expected> {
    let mut r = Reader::new("", tokens, false, false);
    let _ = crate::refusal_parser::read(&mut r);
    r.p.tried(tokens.len() - 1)
}

/// Reads a patch with the parser compiled from its printing grammar, as
/// the model's patching applies it (without the texts).
pub fn syntax(text: &str) -> Result<Syntax, Error> {
    parse(&lexer::tokenize_in(text, true)?)
}

/// Reads the patch of `tokens` as the model's patching applies it.
pub(crate) fn parse(tokens: &[Token]) -> Result<Syntax, Error> {
    let mut r = Reader::new("", tokens, false, false);
    crate::patch_parser::read(&mut r)?;
    Ok(r.syntax.expect("a patch read"))
}

/// Reads the patch of `tokens`, recovering after an error in an
/// operation: every error, in order, and the patch of the operations
/// read (`None` when its head is wrong).
pub(crate) fn parse_recovering(tokens: &[Token]) -> (Option<Syntax>, Vec<Error>) {
    let mut r = Reader::new("", tokens, false, true);
    match crate::patch_parser::read(&mut r) {
        Ok(_) => (r.syntax, r.p.errors),
        Err(e) => {
            r.p.errors.push(e);
            (None, r.p.errors)
        }
    }
}

/// What the parser tried at the end of `tokens`, which ends at a cursor.
pub(crate) fn expected_at_end(tokens: &[Token]) -> Vec<Expected> {
    let mut r = Reader::new("", tokens, false, false);
    let _ = crate::patch_parser::read(&mut r);
    r.p.tried(tokens.len() - 1)
}
