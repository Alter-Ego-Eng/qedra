//! Model transformations, in controlled natural language
//! (`model/transformations/*.tuml`, step 21):
//!
//! ```text
//! Transformation Procedures, version 1, from Bounded and Qed to Procedure.
//!
//! The moves of an Event are each Transition identified by the transitions of the event.
//!
//! Make a Branch from a Transition:
//!   - source: the source of the transition
//!   - guarded: whether the transition has a guard
//! ```
//!
//! Like `.tuml`, the parser is hand-written, deterministic and never
//! backtracks (one token of lookahead decides every choice), and `print`
//! gives the one canonical form. Names are lower-case words, ended by the
//! words of the language ([`STOP`]); class names are capitalised. The
//! printing grammar reads too ([`reading`], step 56b).

use super::Error;
use super::lexer::{Pos, Tok, Token, tokenize};
use super::names::{camel, words};
use crate::transformation::{
    Derived, Item, Mapping, Naming, Refusal, Relation, Source, Term, Transformation,
};
pub mod reading;
/// The canonical text of a transformation, as the printing grammar
/// `model/grammar/transformation.print.ebnf` writes it (step 56a); the
/// grammar prints every transformation the parser reads.
pub fn print(t: &Transformation) -> String {
    let printed = crate::transformation_printer::print(t);
    printed.unwrap_or_else(|| panic!("cannot print the transformation {}", t.name))
}

/// The words that end a name.
pub const STOP: &[&str] = &[
    "a",
    "an",
    "and",
    "are",
    "at",
    "before",
    "by",
    "distinct",
    "each",
    "equal",
    "false",
    "first",
    "followed",
    "from",
    "greater",
    "has",
    "identified",
    "if",
    "indented",
    "is",
    "least",
    "less",
    "minus",
    "most",
    "no",
    "not",
    "nothing",
    "of",
    "or",
    "otherwise",
    "negative",
    "sorted",
    "such",
    "than",
    "that",
    "the",
    "there",
    "to",
    "true",
    "whether",
    "with",
    "within",
];

/// The variable an object of a class is named by: `BoundedClass` is
/// `the bounded class` (`boundedClass`).
pub fn variable(class: &str) -> String {
    let w: Vec<String> = words(class)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    camel(&w)
}

/// Whether a text is a transformation (it starts with `Transformation`).
pub fn is_transformation(text: &str) -> bool {
    text.trim_start().starts_with("Transformation ")
}

/// Parse a transformation.
pub fn parse(text: &str) -> Result<Transformation, Error> {
    let mut p = Parser {
        toks: tokenize(text)?,
        i: 0,
    };
    p.transformation()
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
    }

    fn peek_at(&self, k: usize) -> &Tok {
        &self.toks[(self.i + k).min(self.toks.len() - 1)].tok
    }

    fn pos(&self) -> Pos {
        self.toks[self.i].pos
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.i].tok.clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn found(&self) -> String {
        match self.peek() {
            Tok::Word(w) => format!("\"{w}\""),
            Tok::Number(n) => n.clone(),
            Tok::Str(s) => format!("\"{s}\" (quoted)"),
            Tok::Colon => "\":\"".into(),
            Tok::Comma => "\",\"".into(),
            Tok::Period => "\".\"".into(),
            Tok::LParen => "\"(\"".into(),
            Tok::RParen => "\")\"".into(),
            Tok::Dash => "\"-\"".into(),
            Tok::Op(o) => format!("\"{o}\""),
            Tok::Super(d) => format!("the exponent {d}"),
            Tok::Call(f) => format!("\"{f}(\""),
            Tok::Description(_) => "a description".into(),
            Tok::Eof => "the end of the text".into(),
        }
    }

    fn fail<T>(&self, expected: &str) -> Result<T, Error> {
        Err(Error::at(
            self.pos(),
            format!("expected {expected}, found {}", self.found()),
        ))
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Word(x) if x == w)
    }

    fn is_word_at(&self, k: usize, w: &str) -> bool {
        matches!(self.peek_at(k), Tok::Word(x) if x == w)
    }

    fn word(&mut self, w: &str) -> Result<(), Error> {
        if self.is_word(w) {
            self.next();
            Ok(())
        } else {
            self.fail(&format!("\"{w}\""))
        }
    }

    fn words(&mut self, ws: &str) -> Result<(), Error> {
        for w in ws.split(' ') {
            self.word(w)?;
        }
        Ok(())
    }

    fn tok(&mut self, t: Tok, what: &str) -> Result<(), Error> {
        if *self.peek() == t {
            self.next();
            Ok(())
        } else {
            self.fail(what)
        }
    }

    fn is_upper_at(&self, k: usize) -> bool {
        matches!(self.peek_at(k), Tok::Word(w) if w.starts_with(|c: char| c.is_ascii_uppercase()))
    }

    fn is_upper(&self) -> bool {
        matches!(self.peek(), Tok::Word(w) if w.starts_with(|c: char| c.is_ascii_uppercase()))
    }

    /// A capitalised name: a class or a model.
    fn upper(&mut self) -> Result<String, Error> {
        if self.is_upper() {
            let Tok::Word(w) = self.next() else {
                unreachable!()
            };
            Ok(w)
        } else {
            self.fail("a capitalised name")
        }
    }

    /// `with operator "Equal", left (…) and right (…)`: the fields of an
    /// instance, after its class; commas between them, `and` before the
    /// last.
    fn instance(&mut self, made: String) -> Result<Term, Error> {
        self.word("with")?;
        let mut fields = Vec::new();
        let mut values = Vec::new();
        loop {
            fields.push(self.name()?);
            values.push(self.primary()?);
            let next_is_name = matches!(self.peek_at(1), Tok::Word(w)
                if w.starts_with(|c: char| c.is_ascii_lowercase()) && !STOP.contains(&w.as_str()));
            if *self.peek() == Tok::Comma && next_is_name {
                self.next();
            } else if self.is_word("and") && next_is_name {
                self.next();
                fields.push(self.name()?);
                values.push(self.primary()?);
                break;
            } else {
                break;
            }
        }
        Ok(Term::Instance {
            made,
            fields,
            values,
        })
    }

    fn is_name_word(&self) -> bool {
        matches!(self.peek(), Tok::Word(w)
            if w.starts_with(|c: char| c.is_ascii_lowercase()) && !STOP.contains(&w.as_str()))
    }

    /// A name: lower-case words up to a word of the language, as camelCase.
    /// `by` is part of a name when `of` follows it (`the satisfied by of
    /// the requirement`): after `followed by`, `identified by` and `sorted
    /// by` comes a value, which never starts with `of`.
    fn name(&mut self) -> Result<String, Error> {
        let mut ws = Vec::new();
        loop {
            if self.is_name_word() {
                let Tok::Word(w) = self.next() else {
                    unreachable!()
                };
                ws.push(w);
            } else if !ws.is_empty() && self.is_word("by") && self.is_word_at(1, "of") {
                self.next();
                ws.push("by".to_string());
            } else {
                break;
            }
        }
        if ws.is_empty() {
            return self.fail("a name (lower-case words)");
        }
        Ok(camel(&ws))
    }

    fn article(&mut self) -> Result<(), Error> {
        if self.is_word("a") || self.is_word("an") {
            self.next();
            Ok(())
        } else {
            self.fail("\"a\" or \"an\"")
        }
    }

    fn description(&mut self) -> Option<String> {
        if let Tok::Description(d) = self.peek().clone() {
            self.next();
            Some(d)
        } else {
            None
        }
    }

    fn number(&mut self) -> Result<i64, Error> {
        match self.peek().clone() {
            Tok::Number(n) => {
                let pos = self.pos();
                self.next();
                n.parse()
                    .map_err(|_| Error::at(pos, format!("{n} is not a whole number")))
            }
            _ => self.fail("a number"),
        }
    }

    fn transformation(&mut self) -> Result<Transformation, Error> {
        self.word("Transformation")?;
        let name = self.upper()?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("version")?;
        let version = self.number()?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("from")?;
        let mut sources = vec![self.upper()?];
        while self.is_word("and") {
            self.next();
            sources.push(self.upper()?);
        }
        self.word("to")?;
        let target = self.upper()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        let mut t = Transformation {
            name,
            version,
            sources,
            target,
            description,
            derived: Vec::new(),
            mappings: Vec::new(),
            refusals: Vec::new(),
        };
        loop {
            if self.is_word("The") {
                t.derived.push(self.derived()?);
            } else if self.is_word("Refuse") {
                t.refusals.push(self.refusal()?);
            } else if self.is_word("Make") {
                t.mappings.push(self.mapping()?);
            } else if *self.peek() == Tok::Eof {
                return Ok(t);
            } else {
                return self.fail("\"The\", \"Refuse\", \"Make\" or the end of the text");
            }
        }
    }

    /// `Refuse an Attribute [of M] [at TERM] if CONDITION: MESSAGE.`
    fn refusal(&mut self) -> Result<Refusal, Error> {
        self.word("Refuse")?;
        self.article()?;
        let class = self.upper()?;
        let model = if self.is_word("of") {
            self.next();
            Some(self.upper()?)
        } else {
            None
        };
        let element = if self.is_word("at") {
            self.next();
            Some(self.primary()?)
        } else {
            None
        };
        self.word("if")?;
        let condition = self.condition()?;
        self.tok(Tok::Colon, "\":\" and the reason")?;
        let message = self.term()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        Ok(Refusal {
            class,
            model,
            element,
            condition,
            message,
            description,
        })
    }

    /// `The moves of an Event [of M] are TERM.`
    fn derived(&mut self) -> Result<Derived, Error> {
        self.word("The")?;
        let name = self.name()?;
        self.word("of")?;
        self.article()?;
        let class = self.upper()?;
        // `of Procedure`: when an earlier source has a class of that name.
        let model = if self.is_word("of") {
            self.next();
            Some(self.upper()?)
        } else {
            None
        };
        let many = if self.is_word("are") {
            self.next();
            true
        } else {
            self.word("is")?;
            false
        };
        let value = self.term()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();
        Ok(Derived {
            name,
            class,
            model,
            many,
            value,
            description,
        })
    }

    /// `Make a Branch from a Transition [and a ...]:` then items.
    fn mapping(&mut self) -> Result<Mapping, Error> {
        self.word("Make")?;
        self.article()?;
        let made = self.upper()?;
        let label = self.label()?;
        self.word("from")?;
        let mut sources = Vec::new();
        loop {
            self.article()?;
            let class = self.upper()?;
            let model = if self.is_word("of") {
                self.next();
                Some(self.upper()?)
            } else {
                None
            };
            // `a Class (the owner)`: a name for the source.
            let variable = if *self.peek() == Tok::LParen {
                self.next();
                self.word("the")?;
                let name = self.name()?;
                self.tok(Tok::RParen, "\")\"")?;
                name
            } else {
                variable(&class)
            };
            sources.push(Source {
                variable,
                class,
                model,
            });
            if self.is_word("and") {
                self.next();
            } else {
                break;
            }
        }
        // `… when the value of the int lit is less than 0`: the mapping
        // applies only when this holds.
        let condition = if self.is_word("when") {
            self.next();
            Some(self.condition()?)
        } else {
            None
        };
        // `Make a ThisExpression from an AttrRef.`: a class with no
        // attributes is made with no items.
        if *self.peek() == Tok::Period {
            self.next();
            return Ok(Mapping {
                made,
                label,
                sources,
                condition,
                items: Vec::new(),
                description: self.description(),
            });
        }
        self.tok(
            Tok::Colon,
            "\":\" (or \".\" when the made class has no attributes)",
        )?;
        let description = self.description();
        let mut items = Vec::new();
        while *self.peek() == Tok::Dash {
            self.next();
            let field = self.name()?;
            self.tok(Tok::Colon, "\":\"")?;
            let value = self.term()?;
            let description = self.description();
            items.push(Item {
                field,
                value,
                description,
            });
        }
        if items.is_empty() {
            return self.fail("\"-\" and an attribute of the made class");
        }
        Ok(Mapping {
            made,
            label,
            sources,
            condition,
            items,
            description,
        })
    }

    /// `, the key,` after a made class: the label of a mapping.
    fn label(&mut self) -> Result<Option<String>, Error> {
        if *self.peek() == Tok::Comma && self.is_word_at(1, "the") {
            self.next();
            self.next();
            let label = self.name()?;
            self.tok(Tok::Comma, "\",\" after the label")?;
            Ok(Some(label))
        } else {
            Ok(None)
        }
    }

    /// A value: primaries joined by `followed by` (step 34b).
    fn term(&mut self) -> Result<Term, Error> {
        let first = self.part()?;
        if !self.is_word("followed") {
            return Ok(first);
        }
        let mut parts = vec![first];
        while self.is_word("followed") {
            self.words("followed by")?;
            parts.push(self.part()?);
        }
        Ok(Term::Join { parts })
    }

    /// A part of a value: a primary, possibly less others (`the capacity
    /// of the value minus 1`), possibly `indented by N`.
    fn part(&mut self) -> Result<Term, Error> {
        let mut text = self.primary()?;
        while self.is_word("minus") {
            self.next();
            text = Term::Difference {
                left: Box::new(text),
                right: Box::new(self.primary()?),
            };
        }
        if !(self.is_word("indented") && self.is_word_at(1, "by")) {
            return Ok(text);
        }
        self.words("indented by")?;
        Ok(Term::Indented {
            text: Box::new(text),
            by: self.number()?,
        })
    }

    /// `(A if C, B if D, otherwise E)`, after its `(`.
    fn cases(&mut self, first: Term) -> Result<Term, Error> {
        let (mut values, mut conditions) = (Vec::new(), Vec::new());
        let mut value = Some(first);
        loop {
            values.push(match value.take() {
                Some(v) => v,
                None => self.term()?,
            });
            self.word("if")?;
            conditions.push(self.condition()?);
            self.tok(Tok::Comma, "\",\" and another case, or \"otherwise\"")?;
            if self.is_word("otherwise") {
                self.next();
                let other = self.term()?;
                self.tok(Tok::RParen, "\")\"")?;
                return Ok(Term::Cases {
                    values,
                    conditions,
                    other: Box::new(other),
                });
            }
        }
    }

    /// Whether the `(` at the current token opens a conditional value
    /// rather than a group of conditions: a bounded scan to its `)` for
    /// `otherwise`, which only a conditional value has at its own depth.
    fn paren_is_value(&self) -> bool {
        let mut depth = 0usize;
        for k in 0.. {
            match self.peek_at(k) {
                Tok::LParen => depth += 1,
                Tok::RParen if depth <= 1 => return false,
                Tok::RParen => depth -= 1,
                Tok::Eof => return false,
                Tok::Word(w) if depth == 1 && w == "otherwise" => return true,
                _ => {}
            }
        }
        false
    }

    fn primary(&mut self) -> Result<Term, Error> {
        match self.peek().clone() {
            Tok::LParen => {
                self.next();
                let first = self.term()?;
                if self.is_word("if") {
                    return self.cases(first);
                }
                self.tok(Tok::RParen, "\"if\" or \")\"")?;
                Ok(first)
            }
            Tok::Number(_) => Ok(Term::IntTerm {
                value: self.number()?,
            }),
            Tok::Str(s) => {
                self.next();
                Ok(Term::TextTerm { value: s })
            }
            Tok::Word(w) => match w.as_str() {
                "nothing" => {
                    self.next();
                    Ok(Term::Nothing)
                }
                "true" | "false" => {
                    self.next();
                    Ok(Term::TruthTerm { value: w == "true" })
                }
                // `negative 18`: a number; `negative the value of …`: an
                // integer negated.
                "negative" => {
                    self.next();
                    if matches!(self.peek(), Tok::Number(_)) {
                        Ok(Term::IntTerm {
                            value: -self.number()?,
                        })
                    } else {
                        Ok(Term::Opposite {
                            part: Box::new(self.primary()?),
                        })
                    }
                }
                "whether" => {
                    self.next();
                    self.condition()
                }
                // `a new line` and `a blank line`: the texts of one and
                // two line breaks, which a quoted text cannot hold.
                "a" if self.is_word_at(2, "line")
                    && (self.is_word_at(1, "new") || self.is_word_at(1, "blank")) =>
                {
                    self.next();
                    let blank = self.is_word("blank");
                    self.next();
                    self.word("line")?;
                    Ok(Term::TextTerm {
                        value: if blank { "\n\n" } else { "\n" }.to_string(),
                    })
                }
                "a" | "an" => {
                    self.next();
                    let made = self.upper()?;
                    let label = self.label()?;
                    if label.is_none() && self.is_word("with") {
                        return self.instance(made);
                    }
                    self.word("from")?;
                    let mut sources = vec![self.primary()?];
                    while *self.peek() == Tok::Comma && self.is_word_at(1, "and") {
                        self.next();
                        self.next();
                        sources.push(self.primary()?);
                    }
                    Ok(Term::Make {
                        made,
                        label,
                        sources,
                    })
                }
                "for" if self.is_word_at(1, "each") => {
                    self.words("for each")?;
                    let variable = self.name()?;
                    self.word("of")?;
                    let list = self.primary()?;
                    // `and each argument of the arguments`: side by side.
                    let (second_variable, second_list) =
                        if self.is_word("and") && self.is_word_at(1, "each") {
                            self.words("and each")?;
                            let v = self.name()?;
                            self.word("of")?;
                            (Some(v), Some(Box::new(self.primary()?)))
                        } else {
                            (None, None)
                        };
                    let condition = if self.is_word("such") {
                        self.words("such that")?;
                        Some(Box::new(self.condition()?))
                    } else {
                        None
                    };
                    self.tok(Tok::Comma, "\",\" before the value for each element")?;
                    let body = self.primary()?;
                    Ok(Term::ForEach {
                        variable,
                        list: Box::new(list),
                        second_variable,
                        second_list,
                        condition,
                        body: Box::new(body),
                    })
                }
                "each" => {
                    self.next();
                    if self.is_upper() {
                        let class = self.upper()?;
                        self.words("identified by")?;
                        let ids = self.primary()?;
                        return Ok(Term::Lookup {
                            class,
                            ids: Box::new(ids),
                            each: true,
                        });
                    }
                    let variable = self.name()?;
                    self.word("of")?;
                    let list = self.primary()?;
                    let condition = if self.is_word("such") {
                        self.words("such that")?;
                        Some(Box::new(self.condition()?))
                    } else {
                        None
                    };
                    let key = if self.is_word("sorted") {
                        self.words("sorted by")?;
                        Some(Box::new(self.primary()?))
                    } else {
                        None
                    };
                    Ok(Term::Each {
                        variable,
                        list: Box::new(list),
                        condition,
                        key,
                    })
                }
                "the" => {
                    self.next();
                    // `the texts "a", "b" and "c"`: a list of texts.
                    if self.is_word("texts") && matches!(self.peek_at(1), Tok::Str(_)) {
                        self.next();
                        // Each text after a comma or `and`; a comma or `and`
                        // before anything else ends the list.
                        let mut values = Vec::new();
                        while let Tok::Str(s) = self.peek().clone() {
                            self.next();
                            values.push(s);
                            let more = (*self.peek() == Tok::Comma || self.is_word("and"))
                                && matches!(self.peek_at(1), Tok::Str(_));
                            if !more {
                                break;
                            }
                            self.next();
                        }
                        return Ok(Term::TextsTerm { values });
                    }
                    if ["first", "concatenation", "last", "number"]
                        .iter()
                        .any(|w| self.is_word(w))
                        && self.is_word_at(1, "of")
                    {
                        let Tok::Word(of) = self.peek().clone() else {
                            unreachable!("a word")
                        };
                        self.words(&format!("{of} of"))?;
                        let list = Box::new(self.primary()?);
                        return Ok(match of.as_str() {
                            "first" => Term::First { list },
                            "concatenation" => Term::Concatenation { list },
                            "last" => Term::Last { list },
                            _ => Term::Count { list },
                        });
                    }
                    if self.is_word("numbers") && self.is_word_at(1, "from") {
                        self.words("numbers from")?;
                        let low = Box::new(self.primary()?);
                        self.word("to")?;
                        let high = Box::new(self.primary()?);
                        return Ok(Term::Numbers { low, high });
                    }
                    if self.is_word("decimal") && self.is_word_at(1, "of") {
                        self.words("decimal of")?;
                        let count = self.primary()?;
                        self.words("with decimals")?;
                        return Ok(Term::Decimal {
                            count: Box::new(count),
                            decimals: Box::new(self.primary()?),
                        });
                    }
                    for (phrase, naming) in [
                        ("snake case of", Naming::SnakeCase),
                        ("kebab case of", Naming::KebabCase),
                        ("plural of", Naming::Plural),
                        ("camel case of", Naming::CamelCase),
                        ("constant case of", Naming::ConstantCase),
                        ("words of", Naming::Words),
                        ("article of", Naming::Article),
                        ("capital article of", Naming::CapitalArticle),
                        ("first line of", Naming::FirstLine),
                    ] {
                        let ws: Vec<&str> = phrase.split(' ').collect();
                        if ws.iter().enumerate().all(|(k, w)| self.is_word_at(k, w)) {
                            self.words(phrase)?;
                            return Ok(Term::Named {
                                naming,
                                text: Box::new(self.primary()?),
                            });
                        }
                    }
                    if self.is_upper() {
                        let class = self.upper()?;
                        self.words("identified by")?;
                        let ids = self.primary()?;
                        return Ok(Term::Lookup {
                            class,
                            ids: Box::new(ids),
                            each: false,
                        });
                    }
                    // `the distinct of the query`: an attribute named
                    // `distinct`, not the distinct answers of a navigation.
                    if self.is_word("distinct")
                        && matches!(self.peek_at(1), Tok::Word(w) if w == "of")
                    {
                        self.next();
                        self.next();
                        let object = self.primary()?;
                        return Ok(Term::Nav {
                            name: "distinct".to_string(),
                            object: Box::new(object),
                            distinct: false,
                        });
                    }
                    let distinct = self.is_word("distinct");
                    if distinct {
                        self.next();
                    }
                    let name = self.name()?;
                    if self.is_word("of") {
                        self.next();
                        let object = self.primary()?;
                        // `the part of the values before the value`: the
                        // elements before one of them (`before` ends a name,
                        // so an attribute `part` is never followed by it).
                        if name == "part" && !distinct && self.is_word("before") {
                            self.next();
                            return Ok(Term::Before {
                                list: Box::new(object),
                                item: Box::new(self.primary()?),
                            });
                        }
                        Ok(Term::Nav {
                            name,
                            object: Box::new(object),
                            distinct,
                        })
                    } else if distinct {
                        self.fail("\"of\"")
                    } else {
                        Ok(Term::Var { name })
                    }
                }
                _ => self.fail("a value"),
            },
            _ => self.fail("a value"),
        }
    }

    /// Conditions: `and` and `or` are never mixed without parentheses.
    fn condition(&mut self) -> Result<Term, Error> {
        let first = self.clause()?;
        let (word, mut parts) = if self.is_word("and") {
            ("and", vec![first])
        } else if self.is_word("or") {
            ("or", vec![first])
        } else {
            return Ok(first);
        };
        while self.is_word(word) {
            self.next();
            parts.push(self.clause()?);
        }
        if self.is_word(if word == "and" { "or" } else { "and" }) {
            return Err(Error::at(
                self.pos(),
                "\"and\" and \"or\" are never mixed: group with parentheses",
            ));
        }
        Ok(if word == "and" {
            Term::All { parts }
        } else {
            Term::Any { parts }
        })
    }

    fn clause(&mut self) -> Result<Term, Error> {
        if self.is_word("not") {
            self.next();
            self.tok(Tok::LParen, "\"(\"")?;
            let part = self.condition()?;
            self.tok(Tok::RParen, "\")\"")?;
            return Ok(Term::Negation {
                part: Box::new(part),
            });
        }
        if *self.peek() == Tok::LParen && !self.paren_is_value() {
            self.next();
            let c = self.condition()?;
            self.tok(Tok::RParen, "\")\"")?;
            return Ok(c);
        }
        if self.is_word("there") {
            self.next();
            self.word("is")?;
            self.article()?;
            let (variable, class, list) = if self.is_upper() {
                let class = self.upper()?;
                self.word("within")?;
                let variable = variable(&class);
                let list = self.term()?;
                // `there is a Loop within the value`: any object of the
                // class, whatever it holds.
                if !self.is_word("such") {
                    return Ok(Term::Exists {
                        variable,
                        class: Some(class),
                        list: Box::new(list),
                        condition: Box::new(Term::TruthTerm { value: true }),
                    });
                }
                (variable, Some(class), list)
            } else {
                let variable = self.name()?;
                self.word("of")?;
                (variable, None, self.term()?)
            };
            self.words("such that")?;
            let condition = self.condition()?;
            return Ok(Term::Exists {
                variable,
                class,
                list: Box::new(list),
                condition: Box::new(condition),
            });
        }
        let lhs = self.term()?;
        if self.is_word("has") {
            self.next();
            let present = if self.is_word("no") {
                self.next();
                false
            } else {
                self.article()?;
                true
            };
            let name = self.name()?;
            return Ok(Term::Has {
                object: Box::new(lhs),
                name,
                present,
            });
        }
        self.word("is")?;
        if (self.is_word("a") || self.is_word("an")) && self.is_upper_at(1) {
            self.next();
            return Ok(Term::IsA {
                object: Box::new(lhs),
                class: self.upper()?,
            });
        }
        let relation = if self.is_word("equal") {
            self.words("equal to")?;
            Relation::Equal
        } else if self.is_word("not") {
            self.words("not equal to")?;
            Relation::NotEqual
        } else if self.is_word("less") {
            self.words("less than")?;
            Relation::Less
        } else if self.is_word("greater") {
            self.words("greater than")?;
            Relation::Greater
        } else if self.is_word("at") {
            self.next();
            if self.is_word("least") {
                self.next();
                Relation::AtLeast
            } else {
                self.word("most")?;
                Relation::AtMost
            }
        } else {
            return self.fail("a comparison (\"equal to\", \"less than\", \"at least\", ...)");
        };
        let rhs = self.term()?;
        Ok(Term::Compare {
            lhs: Box::new(lhs),
            relation,
            rhs: Box::new(rhs),
        })
    }
}
