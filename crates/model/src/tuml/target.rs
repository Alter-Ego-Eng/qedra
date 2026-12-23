//! Target models: the conventions of a target language, in controlled
//! natural language (`model/targets/*.tuml`).
//!
//! ```text
//! Target C, version 1.
//! > C11 for microcontrollers.
//!
//! Language:
//!   - typing is static
//!   - unsigned overflow wraps
//!     > C11 6.2.5: unsigned arithmetic is modulo 2^N.
//!
//! Integers are stored in the first type that holds their range:
//!   - "uint8_t": unsigned 8 bits, from 0 to 255, also written "unsigned char"
//!   - "int8_t": signed 8 bits, from negative 128 to 127
//!
//! Values are written:
//!   - truth values: "bool"
//!   - optional values: "Option<{}>"
//!
//! Reserved words, written with the suffix "_":
//!   "auto", "break", "case".
//!
//! Statuses:
//!   - ok: "OK"
//!     > The operation happened.
//!
//! Refused:
//!   - an integer without a range
//!     > needs a range (`integer from ... to ...`): C types have a fixed width
//!
//! Emulated:
//!   - lists unrolled
//!     > a list of at most N is N registers and a count
//! ```
//!
//! Hardware stores each integer in a register of its own width instead:
//! `Integers are stored in registers exactly as wide as their range.`
//!
//! Code names are quoted: they are taken literally. Like `.tuml`, the parser
//! is hand-written, deterministic and never backtracks, and `print` gives the
//! one canonical form.

use super::Error;
use super::lexer::{Pos, Tok, Token, tokenize};

pub use super::target_words::*;
use super::target_words::{CONSTRUCTS, OUTCOMES, REWRITES, outcome_words};
use crate::target::{
    Construct, Emulation, Idiom, IdiomUse, LanguageFact, Outcome, Refusal, Rewrite, Status,
    Storage, StorageType, Target, TypeSpelling, ValueKind,
};

/// Parse a target model.
pub fn parse(text: &str) -> Result<Target, Error> {
    let mut p = Parser {
        toks: tokenize(text)?,
        i: 0,
    };
    p.target()
}

/// Whether a text is a target model (it starts with `Target`), rather than a
/// domain model.
pub fn is_target(text: &str) -> bool {
    text.trim_start().starts_with("Target ")
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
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

    fn name(&mut self) -> Result<String, Error> {
        match self.peek().clone() {
            Tok::Word(w) => {
                self.next();
                Ok(w)
            }
            _ => self.fail("a name"),
        }
    }

    fn quoted(&mut self) -> Result<String, Error> {
        match self.peek().clone() {
            Tok::Str(s) => {
                self.next();
                Ok(s)
            }
            _ => self.fail("a quoted code name"),
        }
    }

    fn number(&mut self) -> Result<i64, Error> {
        let pos = self.pos();
        match self.peek().clone() {
            Tok::Number(n) => {
                self.next();
                n.parse()
                    .map_err(|_| Error::at(pos, format!("{n} is not a whole number")))
            }
            _ => self.fail("a number"),
        }
    }

    /// `N` or `negative N`.
    fn int(&mut self) -> Result<i64, Error> {
        if self.is_word("negative") {
            self.next();
            Ok(-self.number()?)
        } else {
            self.number()
        }
    }

    fn description(&mut self) -> Option<String> {
        match self.peek().clone() {
            Tok::Description(d) => {
                self.next();
                Some(d)
            }
            _ => None,
        }
    }

    fn target(&mut self) -> Result<Target, Error> {
        self.word("Target")?;
        let name = self.name()?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("version")?;
        let version = self.number()?;
        self.tok(Tok::Period, "\".\"")?;
        let description = self.description();

        let mut facts: Vec<LanguageFact> = Vec::new();
        if self.is_word("Language") {
            self.next();
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let pos = self.pos();
                let mut fact = self.fact()?;
                if facts.iter().any(|f| fact_key(f) == fact_key(&fact)) {
                    return Err(Error::at(
                        pos,
                        format!("the {} is stated twice", fact_key(&fact)),
                    ));
                }
                fact.description = self.description();
                facts.push(fact);
            }
            if facts.is_empty() {
                return self.fail("a fact (\"- typing is static\")");
            }
        }

        self.words("Integers are stored")?;
        let (storage, types) = if self.is_word("as") {
            self.words("as unbounded integers")?;
            self.tok(Tok::Period, "\".\"")?;
            (Storage::Unbounded, Vec::new())
        } else if self.in_registers()? {
            self.words("registers exactly as wide as their range")?;
            self.tok(Tok::Period, "\".\"")?;
            (Storage::ExactWidth, Vec::new())
        } else {
            self.words("the first type that holds their range")?;
            self.tok(Tok::Colon, "\":\"")?;
            let mut types = Vec::new();
            while *self.peek() == Tok::Dash {
                self.next();
                types.push(self.storage_type()?);
            }
            if types.is_empty() {
                return self.fail("a type (\"- \\\"name\\\": ...\")");
            }
            (Storage::FirstType, types)
        };

        let mut values: Vec<TypeSpelling> = Vec::new();
        if self.is_word("Values") {
            self.words("Values are written")?;
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let pos = self.pos();
                let kind = self.value_kind()?;
                if values.iter().any(|v| v.kind == kind) {
                    return Err(Error::at(
                        pos,
                        format!("\"{}\" is spelled twice", value_words(&kind)),
                    ));
                }
                self.tok(Tok::Colon, "\":\"")?;
                let pos = self.pos();
                let spelling = self.quoted()?;
                let holes = spelling.matches("{}").count();
                let wanted = usize::from(holds_a_value(&kind));
                if holes != wanted {
                    return Err(Error::at(
                        pos,
                        if wanted == 1 {
                            format!(
                                "the spelling of \"{}\" needs one \"{{}}\" for the type held",
                                value_words(&kind)
                            )
                        } else {
                            format!(
                                "the spelling of \"{}\" holds no other type: no \"{{}}\"",
                                value_words(&kind)
                            )
                        },
                    ));
                }
                values.push(TypeSpelling { kind, spelling });
            }
            if values.is_empty() {
                return self.fail("a kind of value (\"- truth values: \\\"bool\\\"\")");
            }
        }

        let mut reserved = Vec::new();
        let (mut escape_prefix, mut escape_suffix) = (None, None);
        if self.is_word("Reserved") {
            self.words("Reserved words")?;
            self.tok(Tok::Comma, "\",\"")?;
            self.words("written with the")?;
            if self.is_word("prefix") {
                self.next();
                escape_prefix = Some(self.quoted()?);
                if self.is_word("and") {
                    self.words("and the suffix")?;
                    escape_suffix = Some(self.quoted()?);
                }
            } else if self.is_word("suffix") {
                self.next();
                escape_suffix = Some(self.quoted()?);
            } else {
                return self.fail("\"prefix\" or \"suffix\"");
            }
            self.tok(Tok::Colon, "\":\"")?;
            reserved.push(self.quoted()?);
            while *self.peek() == Tok::Comma {
                self.next();
                reserved.push(self.quoted()?);
            }
            self.tok(Tok::Period, "\".\" after the last reserved word")?;
        }

        let mut statuses = Vec::new();
        if self.is_word("Statuses") {
            self.next();
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let meaning = self.outcome()?;
                self.tok(Tok::Colon, "\":\"")?;
                let name = self.quoted()?;
                let pos = self.pos();
                let description = self
                    .description()
                    .ok_or_else(|| Error::at(pos, "a status needs a description (\"> ...\")"))?;
                statuses.push(Status {
                    meaning,
                    name,
                    description,
                });
            }
            if statuses.is_empty() {
                return self.fail("a status (\"- \\\"NAME\\\"\")");
            }
        }
        let mut refuses = Vec::new();
        if self.is_word("Refused") {
            self.next();
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let construct = self.construct()?;
                let pos = self.pos();
                let reason = self
                    .description()
                    .ok_or_else(|| Error::at(pos, "a refusal needs a reason (\"> ...\")"))?;
                refuses.push(Refusal { construct, reason });
            }
            if refuses.is_empty() {
                return self.fail("a refused construct (\"- an integer without a range\")");
            }
        }
        let mut emulations = Vec::new();
        if self.is_word("Emulated") {
            self.next();
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let rewrite = self.rewrite()?;
                let pos = self.pos();
                let reason = self
                    .description()
                    .ok_or_else(|| Error::at(pos, "an emulation needs a reason (\"> ...\")"))?;
                emulations.push(Emulation { rewrite, reason });
            }
            if emulations.is_empty() {
                return self.fail("an emulation (\"- lists unrolled\")");
            }
        }
        let mut idioms = Vec::new();
        if self.is_word("Idioms") {
            self.next();
            self.tok(Tok::Colon, "\":\"")?;
            while *self.peek() == Tok::Dash {
                self.next();
                let pos = self.pos();
                let idiom = self.idiom()?;
                if idioms.iter().any(|u: &IdiomUse| u.idiom == idiom) {
                    return Err(Error::at(
                        pos,
                        format!("the idiom \"{}\" is listed twice", idiom_words(&idiom)),
                    ));
                }
                let pos = self.pos();
                let meaning = self
                    .description()
                    .ok_or_else(|| Error::at(pos, "an idiom needs its meaning (\"> ...\")"))?;
                idioms.push(IdiomUse { idiom, meaning });
            }
            if idioms.is_empty() {
                return self.fail("an idiom (\"- compound assignments\")");
            }
        }
        if *self.peek() != Tok::Eof {
            return self.fail(
                "\"Values are written:\", \"Reserved words\", \"Statuses:\", \"Refused:\", \"Emulated:\", \"Idioms:\" or the end of the text",
            );
        }
        Ok(Target {
            name,
            version,
            storage,
            types,
            reserved,
            escape_prefix,
            escape_suffix,
            statuses,
            refuses,
            description,
            emulations,
            facts,
            idioms,
            values,
        })
    }

    /// A kind of value, in words: `optional values`.
    fn value_kind(&mut self) -> Result<ValueKind, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            self.next();
            words.push(w);
        }
        let text = words.join(" ");
        VALUES
            .iter()
            .find(|(_, w)| *w == text)
            .map(|(k, _)| k.clone())
            .ok_or_else(|| {
                Error::at(
                    pos,
                    format!(
                        "expected a kind of value ({}), found \"{text}\"",
                        VALUES.map(|(_, w)| w).join("; ")
                    ),
                )
            })
    }

    /// An idiom, in words: `compound assignments`.
    fn idiom(&mut self) -> Result<Idiom, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            self.next();
            words.push(w);
        }
        let text = words.join(" ");
        IDIOMS
            .iter()
            .find(|(_, w)| *w == text)
            .map(|(i, _)| i.clone())
            .ok_or_else(|| {
                Error::at(
                    pos,
                    format!(
                        "expected an idiom ({}), found \"{text}\"",
                        IDIOMS.map(|(_, w)| w).join("; ")
                    ),
                )
            })
    }

    /// A language fact, as one of the sentences of `facts()`: `unsigned
    /// overflow wraps`. No sentence is the start of another, so the fact ends
    /// at the first word that completes one.
    fn fact(&mut self) -> Result<LanguageFact, Error> {
        let pos = self.pos();
        let all = facts();
        let mut words: Vec<String> = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            self.next();
            words.push(w);
            let text = words.join(" ");
            if let Some((f, _)) = all.iter().find(|(_, s)| *s == text) {
                return Ok(f.clone());
            }
        }
        let text = words.join(" ");
        let sentences: Vec<&str> = all.iter().map(|(_, w)| w.as_str()).collect();
        Err(Error::at(
            pos,
            format!(
                "expected a fact ({}), found \"{text}\"",
                sentences.join("; ")
            ),
        ))
    }

    /// The meaning of a status, in words: `out of range`.
    fn outcome(&mut self) -> Result<Outcome, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            self.next();
            words.push(w);
        }
        let text = words.join(" ");
        OUTCOMES
            .iter()
            .find(|(_, w)| *w == text)
            .map(|(o, _)| o.clone())
            .ok_or_else(|| {
                let all: Vec<&str> = OUTCOMES.iter().map(|(_, w)| *w).collect();
                Error::at(
                    pos,
                    format!("expected a meaning ({}), found \"{text}\"", all.join(", ")),
                )
            })
    }

    /// `in`, then whether the storage is `registers ...` (else `the first type ...`).
    fn in_registers(&mut self) -> Result<bool, Error> {
        self.word("in")?;
        Ok(self.is_word("registers"))
    }

    /// A refused construct, in words: `an integer without a range`.
    fn construct(&mut self) -> Result<Construct, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) | Tok::Number(w) = self.peek().clone() {
            self.next();
            words.push(w);
        }
        let text = words.join(" ");
        CONSTRUCTS
            .iter()
            .find(|(_, w)| *w == text)
            .map(|(c, _)| c.clone())
            .ok_or_else(|| {
                Error::at(
                    pos,
                    format!(
                        "expected a construct ({}), found \"{text}\"",
                        CONSTRUCTS.map(|(_, w)| w).join("; ")
                    ),
                )
            })
    }

    /// A rewrite, in words: `lists unrolled`.
    fn rewrite(&mut self) -> Result<Rewrite, Error> {
        let pos = self.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.peek().clone() {
            self.next();
            words.push(w);
        }
        let text = words.join(" ");
        REWRITES
            .iter()
            .find(|(_, w)| *w == text)
            .map(|(r, _)| r.clone())
            .ok_or_else(|| {
                Error::at(
                    pos,
                    format!(
                        "expected a rewrite ({}), found \"{text}\"",
                        REWRITES.map(|(_, w)| w).join("; ")
                    ),
                )
            })
    }

    /// `"uint8_t": unsigned 8 bits, from 0 to 255`
    fn storage_type(&mut self) -> Result<StorageType, Error> {
        let name = self.quoted()?;
        self.tok(Tok::Colon, "\":\"")?;
        let signed = if self.is_word("signed") {
            true
        } else if self.is_word("unsigned") {
            false
        } else {
            return self.fail("\"signed\" or \"unsigned\"");
        };
        self.next();
        let bits = self.number()?;
        self.word("bits")?;
        self.tok(Tok::Comma, "\",\"")?;
        self.word("from")?;
        let min = self.int()?;
        self.word("to")?;
        let max = self.int()?;
        let mut spellings = Vec::new();
        if *self.peek() == Tok::Comma {
            self.next();
            self.words("also written")?;
            spellings.push(self.quoted()?);
            while *self.peek() == Tok::Comma {
                self.next();
                spellings.push(self.quoted()?);
            }
        }
        Ok(StorageType {
            name,
            signed,
            bits,
            min,
            max,
            spellings,
        })
    }
}

/// Longest line of the reserved words.
const WIDTH: usize = 80;

fn int(v: i64) -> String {
    if v < 0 {
        format!("negative {}", v.unsigned_abs())
    } else {
        v.to_string()
    }
}

fn quote(s: &str) -> String {
    format!("\"{s}\"")
}

fn description(text: &str, indent: &str) -> String {
    text.lines()
        .map(|l| {
            if l.is_empty() {
                format!("{indent}>\n")
            } else {
                format!("{indent}> {l}\n")
            }
        })
        .collect()
}

/// The canonical text of a target model.
pub fn print(t: &Target) -> String {
    let mut s = format!("Target {}, version {}.\n", t.name, t.version);
    if let Some(d) = &t.description {
        s.push_str(&description(d, ""));
    }
    s.push('\n');
    if !t.facts.is_empty() {
        s.push_str("Language:\n");
        for f in &t.facts {
            s.push_str(&format!("  - {}\n", fact_words(f)));
            if let Some(d) = &f.description {
                s.push_str(&description(d, "    "));
            }
        }
        s.push('\n');
    }
    match t.storage {
        Storage::Unbounded => {
            s.push_str("Integers are stored as unbounded integers.\n");
        }
        Storage::ExactWidth => {
            s.push_str("Integers are stored in registers exactly as wide as their range.\n");
        }
        Storage::FirstType => {
            s.push_str("Integers are stored in the first type that holds their range:\n");
            for ty in &t.types {
                let also = if ty.spellings.is_empty() {
                    String::new()
                } else {
                    let names: Vec<String> = ty.spellings.iter().map(|w| quote(w)).collect();
                    format!(", also written {}", names.join(", "))
                };
                s.push_str(&format!(
                    "  - {}: {} {} bits, from {} to {}{also}\n",
                    quote(&ty.name),
                    if ty.signed { "signed" } else { "unsigned" },
                    ty.bits,
                    int(ty.min),
                    int(ty.max)
                ));
            }
        }
    }
    if !t.values.is_empty() {
        s.push_str("\nValues are written:\n");
        for v in &t.values {
            s.push_str(&format!(
                "  - {}: {}\n",
                value_words(&v.kind),
                quote(&v.spelling)
            ));
        }
    }
    if !t.reserved.is_empty() {
        let escape = match (&t.escape_prefix, &t.escape_suffix) {
            (Some(p), Some(x)) => format!("prefix {} and the suffix {}", quote(p), quote(x)),
            (Some(p), None) => format!("prefix {}", quote(p)),
            (None, Some(x)) => format!("suffix {}", quote(x)),
            (None, None) => "suffix \"\"".to_string(),
        };
        s.push_str(&format!("\nReserved words, written with the {escape}:\n"));
        let mut line = String::from(" ");
        for (i, w) in t.reserved.iter().enumerate() {
            let item = format!(
                " {}{}",
                quote(w),
                if i + 1 == t.reserved.len() { "." } else { "," }
            );
            if line.len() + item.len() > WIDTH && line.len() > 1 {
                s.push_str(&line);
                s.push('\n');
                line = String::from(" ");
            }
            line.push_str(&item);
        }
        s.push_str(&line);
        s.push('\n');
    }
    if !t.statuses.is_empty() {
        s.push_str("\nStatuses:\n");
        for st in &t.statuses {
            s.push_str(&format!(
                "  - {}: {}\n",
                outcome_words(&st.meaning),
                quote(&st.name)
            ));
            s.push_str(&description(&st.description, "    "));
        }
    }
    if !t.refuses.is_empty() {
        s.push_str("\nRefused:\n");
        for r in &t.refuses {
            s.push_str(&format!("  - {}\n", construct_words(&r.construct)));
            s.push_str(&description(&r.reason, "    "));
        }
    }
    if !t.emulations.is_empty() {
        s.push_str("\nEmulated:\n");
        for e in &t.emulations {
            s.push_str(&format!("  - {}\n", rewrite_words(&e.rewrite)));
            s.push_str(&description(&e.reason, "    "));
        }
    }
    if !t.idioms.is_empty() {
        s.push_str("\nIdioms:\n");
        for u in &t.idioms {
            s.push_str(&format!("  - {}\n", idiom_words(&u.idiom)));
            s.push_str(&description(&u.meaning, "    "));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::Overflow;

    const C: &str = "Target C, version 1.\n> C11.\n\nIntegers are stored in the first type that holds their range:\n  - \"uint8_t\": unsigned 8 bits, from 0 to 255\n  - \"int8_t\": signed 8 bits, from negative 128 to 127\n\nReserved words, written with the suffix \"_\":\n  \"auto\", \"break\".\n\nStatuses:\n  - ok: \"OK\"\n    > It happened.\n";

    #[test]
    fn parses_and_prints_canonically() {
        let t = parse(C).unwrap();
        assert_eq!(t.types[1].min, -128);
        assert_eq!(t.reserved, ["auto", "break"]);
        assert_eq!(print(&t), C);
        assert!(is_target(C));
    }

    #[test]
    fn language_facts_and_spellings() {
        let text = "Target C, version 1.\n\nLanguage:\n  - typing is static\n  - pointers may be null\n  - unsigned overflow wraps\n    > C11 6.2.5.\n  - signed overflow is undefined\n  - errors are status codes\n\nIntegers are stored in the first type that holds their range:\n  - \"int32_t\": signed 32 bits, from negative 2147483648 to 2147483647, also written \"int\", \"signed\"\n";
        let t = parse(text).unwrap();
        assert_eq!(t.facts.len(), 5);
        assert_eq!(t.facts[2].unsigned_overflow, Some(Overflow::Wraps));
        assert_eq!(t.facts[2].description.as_deref(), Some("C11 6.2.5."));
        assert_eq!(t.types[0].spellings, ["int", "signed"]);
        assert_eq!(print(&t), text);
        let with_idioms = format!(
            "{text}\nIdioms:\n  - compound assignments\n    > `x += k` sets x to x plus k.\n"
        );
        let t = parse(&with_idioms).unwrap();
        assert_eq!(t.idioms[0].idiom, Idiom::CompoundAssignments);
        assert_eq!(print(&t), with_idioms);
        let e = parse(&format!(
            "{with_idioms}  - compound assignments\n    > again\n"
        ))
        .unwrap_err();
        assert!(e.message.contains("listed twice"), "{e}");
        let twice = text.replace("errors are status codes", "unsigned overflow traps");
        let e = parse(&twice).unwrap_err();
        assert!(
            e.message.contains("the unsigned overflow is stated twice"),
            "{e}"
        );
        let e = parse(&text.replace("typing is static", "typing is strong")).unwrap_err();
        assert!(e.message.contains("expected a fact"), "{e}");
    }

    #[test]
    fn values_are_written() {
        let text = "Target Rust, version 1.\n\nIntegers are stored as unbounded integers.\n\nValues are written:\n  - truth values: \"bool\"\n  - optional values: \"Option<{}>\"\n  - values of their own kind: \"Box<{}>\"\n";
        let t = parse(text).unwrap();
        assert_eq!(t.values[1].kind, ValueKind::OptionalValues);
        assert_eq!(t.values[1].spelling, "Option<{}>");
        assert_eq!(print(&t), text);
        let e = parse(&format!("{text}  - truth values: \"Bool\"\n")).unwrap_err();
        assert!(
            e.message.contains("\"truth values\" is spelled twice"),
            "{e}"
        );
        let e = parse(&text.replace("Option<{}>", "Option")).unwrap_err();
        assert!(e.message.contains("needs one \"{}\""), "{e}");
        let e = parse(&text.replace("\"bool\"", "\"{}\"")).unwrap_err();
        assert!(e.message.contains("holds no other type"), "{e}");
        let e = parse(&text.replace("truth values", "booleans")).unwrap_err();
        assert!(e.message.contains("expected a kind of value"), "{e}");
    }

    #[test]
    fn hardware_storage() {
        let text = "Target SystemVerilog, version 1.\n\nIntegers are stored in registers exactly as wide as their range.\n";
        let t = parse(text).unwrap();
        assert_eq!(t.storage, Storage::ExactWidth);
        assert_eq!(print(&t), text);
    }

    #[test]
    fn errors_name_what_was_expected() {
        let e = parse("Target C, version 1.\n\nIntegers are stored in the first type that holds their range:\n  - \"x\": wide 8 bits, from 0 to 1\n").unwrap_err();
        assert_eq!((e.pos.line, e.pos.column), (4, 10));
        assert!(e.message.contains("\"signed\" or \"unsigned\""), "{e}");
    }
}
