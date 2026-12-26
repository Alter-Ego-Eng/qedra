//! Requirements and their traces, queries and operations.

use super::formats::Bounds;
use super::*;

impl<'t> Parser<'t> {
    /// The name of a requirement in quotes: words of letters, digits and
    /// hyphens separated by single spaces (`"SRS-12 never overdose"`).
    pub(super) fn requirement_name(&mut self) -> Result<String, Error> {
        let pos = self.pos();
        let name = match self.peek().clone() {
            Tok::Str(s) => {
                self.bump();
                s
            }
            _ => return self.error("the requirement name in quotes"),
        };
        let ok = !name.is_empty()
            && name.split(' ').all(|w| {
                w.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !ok {
            return Err(Error::at(
                pos,
                "a requirement name is words of letters, digits and hyphens separated by single spaces",
            ));
        }
        Ok(name)
    }

    pub(super) fn trace_item(&mut self) -> Result<TraceItem, Error> {
        if self.eat_word("Rule") {
            let pos = self.pos();
            return match self.peek().clone() {
                Tok::Str(s) => {
                    self.bump();
                    Ok(TraceItem::Rule(s, pos))
                }
                _ => self.error("the rule name in quotes"),
            };
        }
        if self.is_word("State") && self.is_word_at(1, "machine") {
            self.bump();
            self.bump();
            return Ok(TraceItem::StateMachine(self.upper("a state machine name")?));
        }
        if self.eat_word("state") {
            return Ok(TraceItem::State(self.upper("a state name")?));
        }
        if self.is_word("on") || self.is_word("after") {
            let pos = self.pos();
            let (event, after) = self.trigger()?;
            self.punct(Tok::Comma)?;
            let source = self.upper("a state name")?;
            self.word("becomes")?;
            let target = self.upper("a state name")?;
            return Ok(TraceItem::Transition {
                event,
                after,
                source,
                target,
                pos,
            });
        }
        if self.eat_word("operation") {
            return Ok(TraceItem::Operation(self.name("an operation name")?));
        }
        if self.eat_word("query") {
            return Ok(TraceItem::Query(self.name("a query name")?));
        }
        if self.eat_word("the") {
            return Ok(TraceItem::Attribute(self.name("an attribute name")?));
        }
        if matches!(self.peek(), Tok::Word(w) if is_upper(w)) {
            return Ok(TraceItem::Element(
                self.upper("a class, enumeration or association")?,
            ));
        }
        self.error(
            "an element that meets the requirement (a class, \"the\" attribute, \"Rule\", \"State machine\", \"state\", \"on\" event, \"operation\" or \"query\")",
        )
    }

    /// Whether `the NAME is a Kind` comes next.
    pub(super) fn kind_test_ahead(&self) -> bool {
        if !self.is_word("the") {
            return false;
        }
        let mut k = 1;
        while matches!(self.peek_at(k), Tok::Word(w) if is_name_word(w) && w != "is") {
            k += 1;
        }
        k > 1
            && self.is_word_at(k, "is")
            && (self.is_word_at(k + 1, "a") || self.is_word_at(k + 1, "an"))
            && matches!(self.peek_at(k + 2), Tok::Word(w) if is_upper(w))
    }

    /// The type of a parameter or result: `[list of at most N] TYPE [of at
    /// most N characters] [from MIN to MAX]`; lists only where `list`.
    pub(super) fn param_type(&mut self, name: Name, list: bool) -> Result<ParamDecl, Error> {
        let (fewest, capacity) = if list && self.is_word("list") {
            self.bump();
            self.word("of")?;
            self.list_bounds(true)?
        } else {
            (None, None)
        };
        let (ty, kind) = self.type_or_kind()?;
        let (length, format) = if ty.text == "text" {
            (self.text_length()?, self.written_as()?)
        } else {
            (
                Bounds {
                    least: None,
                    most: None,
                },
                None,
            )
        };
        let unit = self.measure_unit(&ty)?;
        let decimals = if unit.is_some() {
            self.decimals()?
        } else {
            None
        };
        let range = self.range_with(decimals.unwrap_or(0), ty.text == "decimal")?;
        let mark = if self.at_mark() {
            self.bump();
            self.mark()?
        } else {
            None
        };
        Ok(ParamDecl {
            kind,
            mark,
            name,
            ty,
            range,
            length: length.most,
            min_length: length.least,
            format,
            fewest,
            capacity,
            unit,
            decimals,
        })
    }
}
