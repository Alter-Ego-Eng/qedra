//! Recursive-descent parser for `.tuml`, one function per production of
//! the grammar modules of `model/grammar/qed/`. Produces an unresolved syntax tree; names are
//! resolved to IR ids afterwards (`resolve.rs`). No backtracking: every
//! decision is made from the next token(s), with one bounded scan to tell a
//! parenthesized condition from a parenthesized value.

use super::Error;
use super::lexer::{Pos, Tok, Token};

mod tree;
pub use tree::*;

mod elements;

mod classes;
mod formats;

mod machines;

mod conditions;
mod formulas;
mod values;

mod instances;
mod preferences;

pub mod reading;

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
    Parser::new(tokens, false).document()
}

pub fn parse_patch(tokens: &[Token]) -> Result<Patch, Error> {
    Parser::new(tokens, false).patch()
}

/// Parse a patch, recovering after an error in an operation: every error, in
/// order, and the patch of the operations that parse (`None` when the header
/// itself is wrong).
pub fn parse_patch_recovering(tokens: &[Token]) -> (Option<Patch>, Vec<Error>) {
    let mut p = Parser::new(tokens, true);
    match p.patch() {
        Ok(patch) => (Some(patch), p.errors),
        Err(e) => {
            p.errors.push(e);
            (None, p.errors)
        }
    }
}

/// Parse a model, recovering after an error in a declaration: every error,
/// in order, and the document of the declarations that parse (`None` when
/// the header itself is wrong).
pub fn parse_recovering(tokens: &[Token]) -> (Option<Document>, Vec<Error>) {
    let mut p = Parser::new(tokens, true);
    match p.document() {
        Ok(doc) => (Some(doc), p.errors),
        Err(e) => {
            p.errors.push(e);
            (None, p.errors)
        }
    }
}

/// What may come at the end of `tokens` (the text up to a cursor): the words,
/// symbols and kinds of names the grammar allows there, in the order the
/// parser tries them. Empty if the parser stops before the end.
pub fn expected_at_end(tokens: &[Token], patch: bool) -> Vec<Expected> {
    let mut p = Parser::new(tokens, !patch);
    let _ = if patch {
        p.patch().map(|_| ())
    } else {
        p.document().map(|_| ())
    };
    let probes = p.probes.into_inner();
    if probes.0 == tokens.len() - 1 {
        probes.1
    } else {
        Vec::new()
    }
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

struct Parser<'t> {
    tokens: &'t [Token],
    i: usize,
    /// The furthest token index probed, and what was tried there.
    probes: std::cell::RefCell<(usize, Vec<Expected>)>,
    /// Recover after an error in a declaration (models only).
    recover: bool,
    errors: Vec<Error>,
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

fn is_upper(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_uppercase())
}

fn is_name_word(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_lowercase()) && !RESERVED.contains(&w)
}

impl<'t> Parser<'t> {
    fn new(tokens: &'t [Token], recover: bool) -> Self {
        Parser {
            tokens,
            i: 0,
            probes: std::cell::RefCell::new((0, Vec::new())),
            recover,
            errors: Vec::new(),
        }
    }
    /// Note that `e` was tried at token `index`.
    fn probe(&self, index: usize, e: Expected) {
        let index = index.min(self.tokens.len() - 1);
        let mut p = self.probes.borrow_mut();
        if index > p.0 {
            *p = (index, Vec::new());
        }
        if index == p.0 && !p.1.contains(&e) {
            p.1.push(e);
        }
    }
    /// Whether the next token is `t` (a symbol or the end).
    fn at(&self, t: &Tok) -> bool {
        let e = match t {
            Tok::Colon => Expected::Symbol(":"),
            Tok::Comma => Expected::Symbol(","),
            Tok::Period => Expected::Symbol("."),
            Tok::LParen => Expected::Symbol("("),
            Tok::RParen => Expected::Symbol(")"),
            Tok::Dash => Expected::Symbol("-"),
            Tok::Eof => Expected::End,
            _ => return self.peek() == t,
        };
        self.probe(self.i, e);
        self.peek() == t
    }
    fn peek(&self) -> &Tok {
        &self.tokens[self.i].tok
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.tokens[(self.i + k).min(self.tokens.len() - 1)].tok
    }
    fn pos(&self) -> Pos {
        self.tokens[self.i].pos
    }
    fn bump(&mut self) -> &Token {
        let t = &self.tokens[self.i];
        if self.i + 1 < self.tokens.len() {
            self.i += 1;
        }
        t
    }
    fn is_word(&self, w: &str) -> bool {
        self.probe(self.i, Expected::Word(w.to_string()));
        matches!(self.peek(), Tok::Word(x) if x == w)
    }
    fn is_word_at(&self, k: usize, w: &str) -> bool {
        self.probe(self.i + k, Expected::Word(w.to_string()));
        matches!(self.peek_at(k), Tok::Word(x) if x == w)
    }
    fn eat_word(&mut self, w: &str) -> bool {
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
    fn error_value(&self, expected: &str) -> Error {
        let mut e = self.error_text(expected);
        let probes = self.probes.borrow();
        if probes.0 == self.i {
            e.expected = probes.1.clone();
        }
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
    fn word(&mut self, w: &str) -> Result<(), Error> {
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
    fn punct(&mut self, t: Tok) -> Result<(), Error> {
        if self.at(&t) {
            self.bump();
            Ok(())
        } else {
            self.error(&describe(&t))
        }
    }
    fn upper(&mut self, what: &str) -> Result<Ident, Error> {
        self.probe(self.i, Expected::Upper(what.to_string()));
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Word(w) if is_upper(&w) => {
                self.bump();
                Ok(Ident { text: w, pos })
            }
            _ => self.error(&format!("{what} starting with a capital letter")),
        }
    }
    fn name(&mut self, what: &str) -> Result<Name, Error> {
        self.probe(self.i, Expected::Name(what.to_string()));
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
    fn description(&mut self) -> Option<String> {
        match self.peek().clone() {
            Tok::Description(text) => {
                self.bump();
                Some(text)
            }
            _ => None,
        }
    }

    fn article(&mut self) -> Result<(), Error> {
        if self.eat_word("A") || self.eat_word("An") {
            Ok(())
        } else {
            self.error("\"A\" or \"An\"")
        }
    }
    fn lower_article(&mut self) -> Result<(), Error> {
        if self.eat_word("a") || self.eat_word("an") {
            Ok(())
        } else {
            self.error("\"a\" or \"an\"")
        }
    }

    fn document(&mut self) -> Result<Document, Error> {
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

    /// `is defined in code.` and the description after it.
    fn defined_in_code(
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

    /// Skip to the next patch operation: `Add`, `Replace` or `Remove` at the
    /// start of a line, after the one that failed (which began at `begin`).
    fn skip_operation(&mut self, begin: usize) {
        while *self.peek() != Tok::Eof {
            let t = &self.tokens[self.i];
            if self.i > begin
                && t.pos.column == 1
                && matches!(&t.tok, Tok::Word(w) if ["Add", "Replace", "Remove", "Move"].contains(&w.as_str()))
            {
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

    fn patch(&mut self) -> Result<Patch, Error> {
        self.word("Patch")?;
        self.word("for")?;
        let model = self.upper("a model name")?;
        self.punct(Tok::Comma)?;
        self.word("version")?;
        let version = self.version(&model)?;
        self.punct(Tok::Period)?;
        let description = self.description();
        let mut ops = Vec::new();
        loop {
            let begin = self.i;
            match self.operation() {
                Ok(op) => ops.push(op),
                Err(e) if self.recover => {
                    self.errors.push(e);
                    self.skip_operation(begin);
                    self.mark_skipped(begin);
                }
                Err(e) => return Err(e),
            }
            if self.at(&Tok::Eof) {
                break;
            }
        }
        Ok(Patch {
            model,
            version,
            description,
            ops,
        })
    }

    fn starts_declaration(&self) -> bool {
        [
            "A",
            "An",
            "Rule",
            "Preference",
            "State",
            "Association",
            "Operation",
            "Query",
            "Requirement",
            "The",
        ]
        .iter()
        .any(|w| self.is_word(w))
    }

    fn declarations(&mut self) -> Result<Vec<Decl>, Error> {
        self.punct(Tok::Colon)?;
        let mut decls = vec![self.declaration_in(false)?];
        while self.starts_declaration() {
            decls.push(self.declaration_in(false)?);
        }
        Ok(decls)
    }

    fn operation(&mut self) -> Result<Op, Error> {
        if self.eat_word("Add") {
            return Ok(Op::Add(self.declarations()?));
        }
        if self.eat_word("Replace") {
            return Ok(Op::Replace(self.declarations()?));
        }
        if self.is_word("Change") {
            let pos = self.pos();
            self.bump();
            let decls = self.declarations()?;
            if !decls.iter().all(|d| matches!(d, Decl::Instance(_))) {
                return Err(Error::at(
                    pos,
                    "\"Change:\" sets values of instances; use \"Replace:\" for other elements",
                ));
            }
            return Ok(Op::Change(decls));
        }
        if self.eat_word("Use") {
            let mut names = vec![self.upper("a model name")?];
            while self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
                names.push(self.upper("a model name")?);
            }
            self.punct(Tok::Period)?;
            return Ok(Op::Use(names));
        }
        if self.eat_word("Move") {
            let mut names = vec![self.upper("the name of a class, enumeration or association")?];
            while self.at(&Tok::Comma) || self.is_word("and") {
                self.bump();
                names.push(self.upper("the name of a class, enumeration or association")?);
            }
            self.word("to")?;
            let to = self.upper("a model name")?;
            self.punct(Tok::Period)?;
            let description = self.description();
            return Ok(Op::Move {
                names,
                to,
                description,
            });
        }
        if !self.eat_word("Remove") {
            return self
                .error("\"Add:\", \"Replace:\", \"Change:\", \"Use\", \"Move\" or \"Remove\"");
        }
        if self.eat_word("operation") {
            let name = self.name("an operation name")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveOperation(name));
        }
        if self.eat_word("query") {
            let name = self.name("a query name")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveQuery(name));
        }
        if self.eat_word("requirement") {
            let pos = self.pos();
            let name = self.requirement_name()?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveRequirement(name, pos));
        }
        if !self.eat_word("from") {
            let name = self.upper("the name of a class, enumeration or association")?;
            self.punct(Tok::Period)?;
            return Ok(Op::RemoveElement(name));
        }
        if self.eat_word("state") {
            self.word("machine")?;
            let machine = self.upper("a state machine name")?;
            self.word("for")?;
            self.lower_article()?;
            let context = self.upper("a type name")?;
            self.punct(Tok::Colon)?;
            let mut items = Vec::new();
            loop {
                self.punct(Tok::Dash)?;
                items.push(self.machine_item()?);
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
            return Ok(Op::RemoveFromMachine {
                machine,
                context,
                items,
            });
        }
        // `Remove from Courtyard:`: values of an instance, named without
        // an article.
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            let instance = self.upper("the name of an instance")?;
            self.punct(Tok::Colon)?;
            let mut slots = Vec::new();
            loop {
                self.punct(Tok::Dash)?;
                slots.push(self.name("an attribute or the end of an association")?);
                if !self.at(&Tok::Dash) {
                    break;
                }
            }
            return Ok(Op::RemoveFromInstance { instance, slots });
        }
        self.lower_article()?;
        let ty = self.upper("a type name")?;
        self.punct(Tok::Colon)?;
        let mut items = Vec::new();
        loop {
            self.punct(Tok::Dash)?;
            items.push(self.type_item()?);
            if !self.at(&Tok::Dash) {
                break;
            }
        }
        Ok(Op::RemoveFromType { ty, items })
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
        let pos = self.pos();
        let (event, after) = self.trigger()?;
        self.punct(Tok::Comma)?;
        let source = self.upper("a state name")?;
        self.word("becomes")?;
        let target = self.upper("a state name")?;
        Ok(MachineItem::Transition {
            event,
            after,
            source,
            target,
            pos,
        })
    }

    fn declaration(&mut self) -> Result<Decl, Error> {
        self.declaration_in(true)
    }

    /// `full`: a complete declaration as in a model. In a patch (`full` false),
    /// a state machine may omit its states line when only transitions are added.
    fn declaration_in(&mut self, full: bool) -> Result<Decl, Error> {
        if self.is_word("A") || self.is_word("An") {
            self.enum_or_class()
        } else if self.is_word("Rule") {
            self.rule()
        } else if self.is_word("Preference") {
            self.preference()
        } else if self.is_word("State") {
            self.statemachine(full)
        } else if self.is_word("Association") {
            self.association()
        } else if self.is_word("Operation") {
            self.operation_decl()
        } else if self.is_word("Query") {
            self.query()
        } else if self.is_word("Requirement") {
            self.requirement()
        } else if self.is_word("The") && matches!(self.peek_at(1), Tok::Word(w) if is_upper(w)) {
            self.instance()
        } else if self.is_word("The") {
            self.derived()
        } else {
            self.error(
                "a declaration (\"A\", \"An\", \"Rule\", \"Preference\", \"State machine\", \"Association\", \"Operation\", \"Query\", \"Requirement\" or \"The\")",
            )
        }
    }

    // ---- conditions -------------------------------------------------------
}
