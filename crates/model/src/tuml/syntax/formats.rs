//! Text formats and the bounds of texts and lists: `A RunId is text written
//! as an uppercase letter then "-" then 2 digits.`, `text of at least 3 and
//! at most 40 characters written as a RunId`, `list of at least 1 and at
//! most 20` (module `formats` of `model/grammar/qed/`).
//!
//! A pattern is a sequence of parts joined by `then`; a part is how many
//! times it comes, then a text in quotes, characters, or a group in
//! parentheses of parts joined by `then` or alternatives joined by `or`,
//! never both. Every decision is made from the next two tokens.

use super::*;
use crate::ir::{CharacterKind, Pattern};

/// How many times a part comes, as written: once, or from `.0` to `.1`
/// times (`None`: no limit).
#[derive(Clone, Copy)]
enum Count {
    Once,
    /// `a`, `an`: once, before characters only.
    Article,
    Times(i64, Option<i64>),
}

/// The bounds written after `of` (texts) or `list of` (lists): the fewest
/// and the most, either of which may be absent.
pub(super) struct Bounds {
    pub least: Option<i64>,
    pub most: Option<i64>,
}

impl<'t> Parser<'t> {
    /// `exactly N`, `at least N [and at most M]` or `at most M`, each
    /// number at least `floor`; `what` names what is bounded in errors.
    pub(super) fn bounds(&mut self, floor: i64, what: &str) -> Result<Bounds, Error> {
        let pos = self.pos();
        let check = |n: i64, pos: Pos| {
            if n < floor {
                Err(Error::at(pos, format!("{what} holds at least {floor}")))
            } else {
                Ok(n)
            }
        };
        if self.eat_word("exactly") {
            let p = self.pos();
            let n = check(self.bound(0)?, p)?;
            return Ok(Bounds {
                least: Some(n),
                most: Some(n),
            });
        }
        self.word("at")?;
        if self.eat_word("least") {
            let p = self.pos();
            let least = check(self.bound(0)?, p)?;
            if !self.is_word("and") || !self.is_word_at(1, "at") {
                return Ok(Bounds {
                    least: Some(least),
                    most: None,
                });
            }
            self.bump();
            self.word("at")?;
            self.word("most")?;
            let p = self.pos();
            let most = self.bound(0)?;
            if most < least {
                return Err(Error::at(
                    p,
                    format!("at most {most} is fewer than at least {least}"),
                ));
            }
            if most == least {
                return Err(Error::at(pos, format!("write \"exactly {most}\"")));
            }
            return Ok(Bounds {
                least: Some(least),
                most: Some(most),
            });
        }
        self.word("most")?;
        let p = self.pos();
        let most = check(self.bound(0)?, p)?;
        Ok(Bounds {
            least: None,
            most: Some(most),
        })
    }

    /// The bounds after `list of`: `(fewest, most)`. A list holds at least
    /// 2 at most (else it is optional), and at least 1 at least, with a
    /// most (else it is `one or more`); a list parameter always has a
    /// most (`param`).
    pub(super) fn list_bounds(&mut self, param: bool) -> Result<(Option<i64>, Option<i64>), Error> {
        let pos = self.pos();
        let b = self.bounds(1, "a list")?;
        match (b.least, b.most) {
            (Some(1), Some(1)) => Err(Error::at(
                pos,
                "a list of exactly 1 is one value: write the type alone",
            )),
            (None, Some(1)) => Err(Error::at(
                pos,
                "a list holds at most 2 or more (write \"optional\" for at most one)",
            )),
            (Some(1), None) if !param => Err(Error::at(
                pos,
                "write \"one or more\" for a list of at least 1",
            )),
            (Some(_), None) if param => Err(Error::at(
                pos,
                "a list parameter holds at most some number of values: write \"at least N and at most M\"",
            )),
            (least, most) => Ok((least, most)),
        }
    }

    /// `of … characters`, after `text`: the fewest and the most characters.
    pub(super) fn text_length(&mut self) -> Result<Bounds, Error> {
        if !self.is_word("of") {
            return Ok(Bounds {
                least: None,
                most: None,
            });
        }
        self.bump();
        let b = self.bounds(1, "a text")?;
        self.word("characters")?;
        Ok(b)
    }

    /// `written as a RunId`, after a text and its length.
    pub(super) fn written_as(&mut self) -> Result<Option<Ident>, Error> {
        if !self.eat_word("written") {
            return Ok(None);
        }
        self.word("as")?;
        self.lower_article()?;
        Ok(Some(self.upper("a text format")?))
    }

    /// `A text has at most 200 characters unless it says otherwise.`
    pub(super) fn text_maximum(&mut self) -> Result<Decl, Error> {
        let pos = self.pos();
        for w in ["A", "text", "has", "at", "most"] {
            self.word(w)?;
        }
        let at = self.pos();
        let most = self.bound(0)?;
        if most < 1 {
            return Err(Error::at(at, "a text holds at least 1"));
        }
        for w in ["characters", "unless", "it", "says", "otherwise"] {
            self.word(w)?;
        }
        self.punct(Tok::Period)?;
        Ok(Decl::TextMaximum { most, pos })
    }

    /// `text written as PATTERN.` or `text of exactly 16 characters,
    /// personal data.` (step 59), after `A NAME is`: at least one of a
    /// length, a pattern and a mark.
    pub(super) fn format_declaration(
        &mut self,
        name: Ident,
        synonyms: Vec<Ident>,
    ) -> Result<Decl, Error> {
        self.word("text")?;
        let length = self.text_length()?;
        let pattern = if self.eat_word("written") {
            self.word("as")?;
            Some(self.pattern_sequence(false)?)
        } else {
            None
        };
        let marked = self.at_mark();
        if !marked && pattern.is_none() && length.least.is_none() && length.most.is_none() {
            return self.error(
                "\"written as\", a length (\"of at most 80 characters\") or a mark (\", personal data\")",
            );
        }
        let mark = if marked {
            self.bump();
            self.mark()?
        } else {
            None
        };
        self.punct(Tok::Period)?;
        Ok(Decl::Format {
            name,
            synonyms,
            length: length.most,
            min_length: length.least,
            mark,
            pattern,
            description: self.description(),
        })
    }

    /// Parts joined by `then`; in a group, alternatives joined by `or` too.
    fn pattern_sequence(&mut self, group: bool) -> Result<Pattern, Error> {
        let first = self.pattern_part()?;
        if group && self.is_word("or") {
            let mut choices = vec![first];
            while self.eat_word("or") {
                if choices.last().is_some_and(has_characters) {
                    return self.error(
                        "\")\": characters come last among the alternatives of a group, as in (\"-\" or a digit)",
                    );
                }
                choices.push(self.pattern_part()?);
            }
            if self.is_word("then") {
                return self.error(
                    "\")\": alternatives joined by \"or\" are not joined by \"then\" too; put parentheses around the parts of an alternative",
                );
            }
            return Ok(Pattern::PatternChoice { choices });
        }
        let mut parts = vec![first];
        while self.eat_word("then") {
            parts.push(self.pattern_part()?);
        }
        if self.is_word("or") {
            return self.error(if group {
                "\"then\" or \")\": parts joined by \"then\" are not joined by \"or\" too; put parentheses around the parts of an alternative"
            } else {
                "\"then\" or \".\": alternatives joined by \"or\" go in parentheses"
            });
        }
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Pattern::PatternSequence { parts }
        })
    }

    /// How many times, then what comes so many times.
    fn pattern_part(&mut self) -> Result<Pattern, Error> {
        let pos = self.pos();
        let count = self.pattern_count()?;
        let item = if let Tok::Str(s) = self.peek().clone() {
            if matches!(count, Count::Article) {
                return Err(Error::at(
                    pos,
                    "\"a\" and \"an\" go before characters: write a text in quotes without them",
                ));
            }
            if s.is_empty() {
                return Err(Error::at(self.pos(), "a text in a format is not empty"));
            }
            self.bump();
            Pattern::PatternText { text: s }
        } else if self.at(&Tok::LParen) {
            if matches!(count, Count::Article) {
                return Err(Error::at(
                    pos,
                    "\"a\" and \"an\" go before characters: write a group without them",
                ));
            }
            self.bump();
            let inner = self.pattern_sequence(true)?;
            self.punct(Tok::RParen)?;
            inner
        } else {
            if matches!(count, Count::Once) {
                return self.error(
                    "how many characters, before them: \"a digit\", \"2 letters\", \"an optional digit\", \"any number of digits\", or a text in quotes",
                );
            }
            self.pattern_characters()?
        };
        Ok(match count {
            Count::Once | Count::Article | Count::Times(1, Some(1)) => item,
            Count::Times(minimum, maximum) => Pattern::PatternRepeat {
                pattern: Box::new(item),
                minimum,
                maximum,
            },
        })
    }

    fn pattern_count(&mut self) -> Result<Count, Error> {
        if self.is_word("an") && self.is_word_at(1, "optional") {
            self.bump();
            self.bump();
            return Ok(Count::Times(0, Some(1)));
        }
        if self.eat_word("a") || self.eat_word("an") {
            return Ok(Count::Article);
        }
        if self.eat_word("any") {
            self.word("number")?;
            self.word("of")?;
            return Ok(Count::Times(0, None));
        }
        if self.eat_word("one") {
            self.word("or")?;
            self.word("more")?;
            return Ok(Count::Times(1, None));
        }
        if self.is_word("at") {
            let pos = self.pos();
            self.bump();
            if self.eat_word("least") {
                let n = self.bound(0)?;
                if n < 0 {
                    return Err(Error::at(pos, "a part comes at least 0 times"));
                }
                return Ok(Count::Times(n, None));
            }
            self.word("most")?;
            let n = self.bound(0)?;
            if n < 1 {
                return Err(Error::at(pos, "a part comes at most once or more"));
            }
            return Ok(Count::Times(0, Some(n)));
        }
        if let Tok::Number(_) = self.peek() {
            let pos = self.pos();
            let n = self.bound(0)?;
            if self.eat_word("to") {
                let p = self.pos();
                let m = self.bound(0)?;
                if m < n || m < 1 {
                    return Err(Error::at(
                        p,
                        format!("{n} to {m}: the second number is at least the first, and 1"),
                    ));
                }
                return Ok(Count::Times(n, Some(m)));
            }
            if n < 1 {
                return Err(Error::at(pos, "a part comes once or more"));
            }
            return Ok(Count::Times(n, Some(n)));
        }
        Ok(Count::Once)
    }

    /// Kinds of characters joined by `or`, and the characters of a text
    /// last: `letters or digits or characters of "_-."`.
    fn pattern_characters(&mut self) -> Result<Pattern, Error> {
        let mut kinds = Vec::new();
        loop {
            if (self.is_word("character") || self.is_word("characters")) && self.is_word_at(1, "of")
            {
                self.bump();
                self.bump();
                let pos = self.pos();
                let Tok::Str(s) = self.peek().clone() else {
                    return self.error("the characters, in quotes");
                };
                if s.is_empty() {
                    return Err(Error::at(pos, "the characters of a format are not empty"));
                }
                self.bump();
                return Ok(Pattern::PatternCharacters {
                    kinds,
                    others: Some(s),
                });
            }
            let kind = self.character_kind()?;
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
            // `or` after characters always joins kinds: characters come
            // last among the alternatives of a group, so that the next
            // word decides.
            if !self.eat_word("or") {
                return Ok(Pattern::PatternCharacters {
                    kinds,
                    others: None,
                });
            }
            if !KINDS.iter().any(|w| self.is_word(w)) {
                return self.error(
                    "a kind of characters after \"or\": characters come last among the alternatives of a group, as in (\"-\" or a digit)",
                );
            }
        }
    }

    fn character_kind(&mut self) -> Result<CharacterKind, Error> {
        let letter = |p: &mut Self| -> Result<(), Error> {
            if p.eat_word("letter") || p.eat_word("letters") {
                Ok(())
            } else {
                p.error("\"letter\"")
            }
        };
        if self.eat_word("digit") || self.eat_word("digits") {
            Ok(CharacterKind::Digit)
        } else if self.eat_word("letter") || self.eat_word("letters") {
            Ok(CharacterKind::Letter)
        } else if self.eat_word("uppercase") {
            letter(self)?;
            Ok(CharacterKind::Uppercase)
        } else if self.eat_word("lowercase") {
            letter(self)?;
            Ok(CharacterKind::Lowercase)
        } else if self.eat_word("character") || self.eat_word("characters") {
            Ok(CharacterKind::Any)
        } else {
            self.error(
                "characters: \"digit\", \"letter\", \"uppercase letter\", \"lowercase letter\", \"character\" or \"character of\" and a text",
            )
        }
    }
}

/// The words a kind of characters begins with.
const KINDS: [&str; 8] = [
    "digit",
    "digits",
    "letter",
    "letters",
    "uppercase",
    "lowercase",
    "character",
    "characters",
];

/// Characters, repeated or not: a part after which `or` adds kinds.
fn has_characters(p: &Pattern) -> bool {
    match p {
        Pattern::PatternCharacters { .. } => true,
        Pattern::PatternRepeat { pattern, .. } => has_characters(pattern),
        _ => false,
    }
}
