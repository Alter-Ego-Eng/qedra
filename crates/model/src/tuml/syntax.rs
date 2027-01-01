//! Recursive-descent parser for `.tuml`, one function per production of
//! the grammar modules of `model/grammar/qed/`. Produces an unresolved syntax tree; names are
//! resolved to IR ids afterwards (`resolve.rs`). No backtracking: every
//! decision is made from the next token(s), with one bounded scan to tell a
//! parenthesized condition from a parenthesized value.

use super::Error;
use super::lexer::{Pos, Tok, Token};
use super::names::Way;

mod tree;
pub use classes::TYPES;
pub use tree::*;

mod elements;

mod classes;
mod formats;

mod machines;

mod conditions;
mod formulas;
mod values;

pub mod reading;

/// Questions and answers, read by the parsers compiled from their printing
/// grammars (step 55).
pub mod asking;

/// Models read by the parser compiled from their printing grammar (step
/// 56b).
pub mod model_reading;
pub mod model_words;

/// The hand-written reader of a patch's head and operations, which the
/// parser compiled from the grammar replaced (step 56b): the oracle the
/// tests read every patch with.
#[cfg(test)]
mod by_hand;

/// Words that end a name, so they cannot appear inside one.
pub const RESERVED: &[&str] = &[
    "a",
    "an",
    "the",
    "is",
    "not",
    "and",
    "or",
    "plus",
    "minus",
    "times",
    "negative",
    "to",
    "if",
    "then",
    "with",
    "set",
    "on",
    "true",
    "false",
    "such",
    "contains",
    "gives",
    "otherwise",
    "before",
    "through",
    "starts",
    "has",
    "have",
    // `… are distinct` (step 28c).
    "are",
    // A value computed in rounds (step 35c): `the x becomes … until …`.
    "becomes",
    "until",
    // Accepted phrases of one word, read as `is equal to` and `is greater
    // than` wherever they stand (step 29c).
    "equals",
    "exceeds",
];

/// Words that end the words of a relative clause (`that the house stands
/// on`), and that a declared verb therefore cannot use: what may follow a
/// value in a condition or an effect.
pub const AFTER_VALUE: &[&str] = &[
    "such",
    "is",
    "are",
    "plus",
    "minus",
    "times",
    "and",
    "or",
    "if",
    "then",
    "otherwise",
    "has",
    "have",
    "becomes",
    "until",
    "equals",
    "exceeds",
    "the",
    "that",
    "afterwards",
];

pub fn parse(tokens: &[Token]) -> Result<Document, Error> {
    model_reading::parse(tokens)
}

/// Parse a patch with the parser compiled from its printing grammar
/// (`model/grammar/patch.print.ebnf`, step 56b; [`reading`]).
pub fn parse_patch(tokens: &[Token]) -> Result<Patch, Error> {
    use super::reply;
    if reply::begins_refusal(tokens) {
        return Err(reply::not_a_patch(tokens).remove(0));
    }
    reading::parse(tokens).map_err(|e| match reply::first_of_two(tokens) {
        Some((_, mut errors)) => errors.remove(0),
        None => e,
    })
}

/// Parse a patch, recovering after an error in an operation: every error, in
/// order, and the patch of the operations that parse (`None` when the header
/// itself is wrong).
pub fn parse_patch_recovering(tokens: &[Token]) -> (Option<Patch>, Vec<Error>) {
    use super::reply;
    if reply::begins_refusal(tokens) {
        return (None, reply::not_a_patch(tokens));
    }
    match reading::parse_recovering(tokens) {
        (patch, errors) if errors.is_empty() => (patch, errors),
        read => reply::first_of_two(tokens).unwrap_or(read),
    }
}

/// Parse a model, recovering after an error in a declaration: every error,
/// in order, and the document of the declarations that parse (`None` when
/// the header itself is wrong).
pub fn parse_recovering(tokens: &[Token]) -> (Option<Document>, Vec<Error>) {
    model_reading::parse_recovering(tokens)
}

/// What may come at the end of `tokens` (the text up to a cursor): the words,
/// symbols and kinds of names the grammar allows there, in the order the
/// parser tries them. Empty if the parser stops before the end.
pub fn expected_at_end(tokens: &[Token], patch: bool) -> Vec<Expected> {
    if patch {
        // The first word is that of a patch or of a refusal (step 63b).
        let mut out = match super::reply::begins_refusal(tokens) {
            true => Vec::new(),
            false => reading::expected_at_end(tokens),
        };
        if tokens.len() == 1 || out.is_empty() {
            out.extend(reading::refusal_goes_on(tokens));
        }
        return out;
    }
    model_reading::expected_at_end(tokens)
}

/// Something the grammar allows at a position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    /// A fixed word: `becomes`, `Rule`, `initially`.
    Word(String),
    /// A symbol: `:`, `,`, `.`, `(`, `)`, `-`.
    Symbol(&'static str),
    /// A name starting with a capital letter (`what`: "a class name", ...).
    Upper(String),
    /// A name of lowercase words (`what`: "an attribute name", ...).
    Name(String),
    /// The end of the text.
    End,
}

/// What the parser tried at a token: as [`Expected`], without making a
/// text of it (most of what is tried is never said).
#[derive(Clone, Copy)]
enum Probe {
    Word(&'static str),
    Symbol(&'static str),
    Upper(&'static str),
    Name(&'static str),
    End,
}

impl From<Probe> for Expected {
    fn from(p: Probe) -> Self {
        match p {
            Probe::Word(w) => Expected::Word(w.to_string()),
            Probe::Symbol(s) => Expected::Symbol(s),
            Probe::Upper(w) => Expected::Upper(w.to_string()),
            Probe::Name(w) => Expected::Name(w.to_string()),
            Probe::End => Expected::End,
        }
    }
}

pub(crate) struct Parser<'t> {
    tokens: &'t [Token],
    i: usize,
    /// The furthest token index probed, and what was tried there.
    probes: std::cell::RefCell<(usize, Vec<Probe>)>,
    /// Recover after an error in a declaration (models only).
    recover: bool,
    errors: Vec<Error>,
    /// A complete model: a patch's declarations may leave out what they do
    /// not change (the states of a state machine).
    full: bool,
    /// The line each declaration of a model read starts on.
    lines: Vec<u32>,
    /// An error was found at the end of the text: nothing is left to read.
    stopped: bool,
    /// Where the `-` of the last list item begun is.
    dash: Pos,
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Word(w) => format!("\"{w}\""),
        Tok::Number(n) => format!("the number {n}"),
        Tok::Str(_) => "text in quotes".into(),
        Tok::Colon => "\":\"".into(),
        Tok::Comma => "\",\"".into(),
        Tok::Period => "\".\"".into(),
        Tok::LParen => "\"(\"".into(),
        Tok::RParen => "\")\"".into(),
        Tok::Dash => "\"-\"".into(),
        Tok::Op(o) => format!("\"{o}\""),
        Tok::Super(d) => format!("the exponent {d}"),
        Tok::Call(f) => format!("\"{f}(\""),
        Tok::Description(_) => "a description (\">\")".into(),
        Tok::Eof => "the end of the file".into(),
    }
}

pub(super) fn is_upper(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_uppercase())
}

fn is_name_word(w: &str) -> bool {
    let b = w.as_bytes();
    let Some(first) = b.first().filter(|c| c.is_ascii_lowercase()) else {
        return false;
    };
    // Most words are no word of the language by their first letter and
    // length alone.
    let maybe = b.len() < 32 && RESERVED_LENGTHS[(first - b'a') as usize] & (1 << b.len()) != 0;
    !(maybe && RESERVED.contains(&w))
}

/// For each first letter, the lengths of the words of [`RESERVED`], a bit
/// each.
const RESERVED_LENGTHS: [u32; 26] = {
    let mut lengths = [0; 26];
    let mut i = 0;
    while i < RESERVED.len() {
        let w = RESERVED[i].as_bytes();
        lengths[(w[0] - b'a') as usize] |= 1 << w.len();
        i += 1;
    }
    lengths
};

impl<'t> Parser<'t> {
    fn new(tokens: &'t [Token], recover: bool) -> Self {
        Parser {
            tokens,
            i: 0,
            probes: std::cell::RefCell::new((0, Vec::new())),
            recover,
            errors: Vec::new(),
            full: true,
            lines: Vec::new(),
            stopped: false,
            dash: Pos::default(),
        }
    }
    /// Note that `e` was tried at token `index`.
    #[inline]
    fn probe(&self, index: usize, e: Probe) {
        let mut p = self.probes.borrow_mut();
        if index > p.0 {
            let index = index.min(self.tokens.len() - 1);
            if index > p.0 {
                p.0 = index;
                p.1.clear();
            }
            p.1.push(e);
        } else if index == p.0 {
            p.1.push(e);
        }
    }
    /// What was tried at token `index`, each once, in order; nothing when
    /// the parser went further, or never came there.
    fn tried(&self, index: usize) -> Vec<Expected> {
        let probes = self.probes.borrow();
        let mut out = Vec::new();
        if probes.0 == index {
            for p in &probes.1 {
                let e = Expected::from(*p);
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
        out
    }
    /// Whether the next token is `t` (a symbol or the end).
    #[inline]
    pub(crate) fn at(&self, t: &Tok) -> bool {
        self.at_ahead(0, t)
    }
    /// Whether the token `k` after the next is `t`.
    pub(crate) fn at_ahead(&self, k: usize, t: &Tok) -> bool {
        let e = match t {
            Tok::Colon => Probe::Symbol(":"),
            Tok::Comma => Probe::Symbol(","),
            Tok::Period => Probe::Symbol("."),
            Tok::LParen => Probe::Symbol("("),
            Tok::RParen => Probe::Symbol(")"),
            Tok::Dash => Probe::Symbol("-"),
            Tok::Eof => Probe::End,
            _ => return self.peek_at(k) == t,
        };
        self.probe(self.i + k, e);
        self.peek_at(k) == t
    }
    fn peek(&self) -> &Tok {
        &self.tokens[self.i].tok
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.tokens[(self.i + k).min(self.tokens.len() - 1)].tok
    }
    pub(crate) fn pos(&self) -> Pos {
        self.tokens[self.i].pos
    }
    pub(crate) fn bump(&mut self) -> &Token {
        let t = &self.tokens[self.i];
        if self.i + 1 < self.tokens.len() {
            self.i += 1;
        }
        t
    }
    pub(crate) fn is_word(&self, w: &'static str) -> bool {
        self.probe(self.i, Probe::Word(w));
        matches!(self.peek(), Tok::Word(x) if x == w)
    }
    pub(crate) fn is_word_at(&self, k: usize, w: &'static str) -> bool {
        self.probe(self.i + k, Probe::Word(w));
        matches!(self.peek_at(k), Tok::Word(x) if x == w)
    }
    fn eat_word(&mut self, w: &'static str) -> bool {
        let yes = self.is_word(w);
        if yes {
            self.bump();
        }
        yes
    }
    fn error<T>(&self, expected: &str) -> Result<T, Error> {
        Err(self.error_value(expected))
    }
    /// The error at the current token, with what was expected there.
    pub(crate) fn error_value(&self, expected: &str) -> Error {
        let mut e = self.error_text(expected);
        e.expected = self.tried(self.i);
        e
    }
    fn error_text(&self, expected: &str) -> Error {
        if matches!(self.peek(), Tok::Description(_)) {
            return Error::at(
                self.pos(),
                format!(
                    "expected {expected}, found a description: a description (\">\") goes right after the line of the element it describes (for a rule, after its condition)"
                ),
            );
        }
        Error::at(
            self.pos(),
            format!("expected {expected}, found {}", describe(self.peek())),
        )
    }
    pub(crate) fn word(&mut self, w: &'static str) -> Result<(), Error> {
        if self.eat_word(w) {
            Ok(())
        } else {
            // The word is what a fix inserts when nothing else was tried here.
            let mut e = self.error_value(&format!("\"{w}\""));
            if e.expected.is_empty() {
                e.expected = vec![Expected::Word(w.to_string())];
            }
            Err(e)
        }
    }
    pub(crate) fn punct(&mut self, t: Tok) -> Result<(), Error> {
        if self.at(&t) {
            self.bump();
            Ok(())
        } else {
            self.error(&describe(&t))
        }
    }
    /// Whether the token `k` ahead is a capitalised word (no probe).
    fn upper_at(&self, k: usize) -> bool {
        matches!(self.peek_at(k), Tok::Word(w) if is_upper(w))
    }
    fn upper(&mut self, what: &'static str) -> Result<Ident, Error> {
        self.probe(self.i, Probe::Upper(what));
        let pos = self.pos();
        match self.peek() {
            Tok::Word(w) if is_upper(w) => {
                let text = w.clone();
                self.bump();
                Ok(Ident { text, pos })
            }
            _ => self.error(&format!("{what} starting with a capital letter")),
        }
    }
    fn name(&mut self, what: &'static str) -> Result<Name, Error> {
        self.probe(self.i, Probe::Name(what));
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek() {
            if !is_name_word(w) {
                break;
            }
            // Texts joined (step 35e): a name ends before `followed by`,
            // so `followed` alone stays a word of names.
            if w == "followed" && matches!(self.peek_at(1), Tok::Word(b) if b == "by") {
                break;
            }
            // A conversion (`the width in millimetres`): a name ends before
            // `in` and a unit, so names never end with `in` and a unit.
            if w == "in" && !words.is_empty() && self.unit_ahead(1) {
                break;
            }
            // A relative clause with a declared verb (`the parcel that the
            // house stands on`): names never end with `that`.
            if w == "that" && !words.is_empty() {
                break;
            }
            words.push(w.clone());
            self.bump();
        }
        if words.is_empty() {
            return Err(self.reserved_in_name(what));
        }
        Ok(Name { words, pos })
    }
    /// Whether the words from token `k` on start with a unit (`square
    /// metres`): what `in` before them converts to.
    fn unit_ahead(&self, k: usize) -> bool {
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek_at(k + words.len()) {
            if words.len() == 8 {
                break;
            }
            words.push(w.clone());
        }
        crate::units::phrase_len(&words).is_some_and(|n| n > 0)
    }
    /// The error for a missing name; when the word there is a word of the
    /// language (`has court`), it says so and suggests the words after it.
    fn reserved_in_name(&self, what: &str) -> Error {
        let mut e = self.error_value(what);
        if let Tok::Word(w) = self.peek()
            && RESERVED.contains(&w.as_str())
        {
            let mut rest = Vec::new();
            while let Tok::Word(x) = self.peek_at(rest.len() + 1) {
                if !is_name_word(x) {
                    break;
                }
                rest.push(x.as_str());
            }
            let example = if rest.is_empty() {
                String::new()
            } else {
                format!(
                    " (for example \"{}\" rather than \"{w} {}\")",
                    rest.join(" "),
                    rest.join(" ")
                )
            };
            e.message = format!(
                "{}: \"{w}\" is a word of the language, which names cannot use; choose other words{example}",
                e.message
            );
        }
        e
    }
    /// An optional description token.
    pub(crate) fn description(&mut self) -> Option<String> {
        let Tok::Description(text) = self.peek() else {
            return None;
        };
        let text = text.clone();
        self.bump();
        Some(text)
    }

    fn article(&mut self) -> Result<(), Error> {
        if self.eat_word("A") || self.eat_word("An") {
            Ok(())
        } else {
            self.error("\"A\" or \"An\"")
        }
    }
    /// What examples are of: `fault margin`, or `a RunId`.
    fn examples_of(&mut self) -> Result<ExamplesOf, Error> {
        if self.is_word("a") || self.is_word("an") {
            self.lower_article()?;
            return Ok(ExamplesOf::Format(self.upper("a kind of text")?));
        }
        Ok(ExamplesOf::Operation(self.name("an operation name")?))
    }
    fn lower_article(&mut self) -> Result<(), Error> {
        if self.eat_word("a") || self.eat_word("an") {
            Ok(())
        } else {
            self.error("\"a\" or \"an\"")
        }
    }

    /// `uses A, B and C and the libraries X and Y` (models, then libraries;
    /// either may be absent, not both).
    fn uses(&mut self) -> Result<(Vec<Ident>, Vec<Ident>), Error> {
        self.word("uses")?;
        let (mut models, mut libraries) = (Vec::new(), Vec::new());
        loop {
            if self.eat_word("the") {
                if !self.eat_word("library") {
                    self.word("libraries")?;
                }
                loop {
                    libraries.push(self.upper("a library name")?);
                    if self.at(&Tok::Comma) || self.is_word("and") {
                        self.bump();
                    } else {
                        break;
                    }
                }
                break;
            }
            models.push(self.upper("a model name, or \"the library\"")?);
            if self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
            } else {
                break;
            }
        }
        Ok((models, libraries))
    }

    /// Skip to the next declaration: a word at the start of a line, after at
    /// least one token.
    fn skip_declaration(&mut self) {
        let start = self.i;
        while *self.peek() != Tok::Eof {
            let t = &self.tokens[self.i];
            if self.i > start && t.pos.column == 1 && matches!(t.tok, Tok::Word(_)) {
                break;
            }
            self.bump();
        }
    }

    fn version(&mut self, after: &Ident) -> Result<i64, Error> {
        match self.peek().clone() {
            Tok::Number(n) if !n.contains('.') => {
                self.bump();
                n.parse()
                    .map_err(|_| Error::at(after.pos, "version number too large"))
            }
            _ => self.error("a whole version number"),
        }
    }

    /// Whether the next word begins a declaration, as the grammar says.
    fn starts_declaration(&self) -> bool {
        let mut starts = false;
        for w in crate::model_parser::BLOCK_STARTS {
            starts |= self.is_word(w);
        }
        starts
    }

    fn type_item(&mut self) -> Result<TypeItem, Error> {
        if self.eat_word("Preference") {
            let pos = self.pos();
            return match self.peek().clone() {
                Tok::Str(s) => {
                    self.bump();
                    Ok(TypeItem::Preference(s, pos))
                }
                _ => self.error("the preference name in quotes"),
            };
        }
        if self.eat_word("Rule") {
            let pos = self.pos();
            return match self.peek().clone() {
                Tok::Str(s) => {
                    self.bump();
                    Ok(TypeItem::Rule(s, pos))
                }
                _ => self.error("the rule name in quotes"),
            };
        }
        if self.eat_word("the") {
            return Ok(TypeItem::Derived(self.name("a derived value name")?));
        }
        if self.is_word("State") && self.is_word_at(1, "machine") {
            self.bump();
            self.bump();
            return Ok(TypeItem::StateMachine(self.upper("a state machine name")?));
        }
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            return Ok(TypeItem::Literal(self.upper("an enumeration value")?));
        }
        Ok(TypeItem::Attribute(self.name(
            "an attribute name, \"the\" derived value, \"Rule\" \"name\", \"State machine\" Name or an enumeration value",
        )?))
    }

    fn machine_item(&mut self) -> Result<MachineItem, Error> {
        if self.eat_word("state") {
            return Ok(MachineItem::State(self.upper("a state name")?));
        }
        if self.is_word("entering") || self.is_word("leaving") {
            let leaving = self.is_word("leaving");
            self.bump();
            return Ok(MachineItem::Action {
                leaving,
                state: self.upper("a state name")?,
            });
        }
        let pos = self.pos();
        let (event, way, source, target) = self.transition_named()?;
        Ok(MachineItem::Transition {
            event,
            way,
            source,
            target,
            pos,
        })
    }
}
