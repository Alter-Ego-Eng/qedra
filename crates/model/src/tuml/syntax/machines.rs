//! State machines (states, triggers, transitions, calls) and associations.

use super::*;

/// The event of a timed transition, whose `after` is at `pos`.
pub(super) fn time_passes(pos: Pos) -> Name {
    Name {
        words: vec!["time".to_string(), "passes".to_string()],
        pos,
    }
}

/// The event of a transition `when finished`, at `pos`.
pub(super) fn finished(pos: Pos) -> Name {
    Name {
        words: vec![super::super::names::FINISHED.to_string()],
        pos,
    }
}

impl<'t> Parser<'t> {
    /// `on EVENT`, `after N UNIT` (a timed transition, whose event is
    /// `time passes`) or `when finished` (whose event is `finished`).
    pub(super) fn trigger(&mut self) -> Result<(Name, Way), Error> {
        let pos = self.pos();
        if self.eat_word("after") {
            let (ms, pos) = self.tuml_duration()?;
            let after = Some(ms);
            return Ok((
                time_passes(pos),
                Way {
                    after,
                    ..Way::default()
                },
            ));
        }
        if self.eat_word("when") {
            self.word("finished")?;
            let completion = true;
            return Ok((
                finished(pos),
                Way {
                    completion,
                    ..Way::default()
                },
            ));
        }
        self.word("on")?;
        Ok((self.name("an event name")?, Way::default()))
    }

    /// `STATE becomes STATE`, `STATE stays` or `STATE stays and moves to
    /// STATE`: the source, whether it stays, and the target.
    pub(super) fn moves(&mut self) -> Result<(Ident, bool, Ident), Error> {
        let source = self.upper("a state name")?;
        if self.eat_word("stays") {
            let target = if self.eat_word("and") {
                self.word("moves")?;
                self.word("to")?;
                self.upper("a state name")?
            } else {
                source.clone()
            };
            return Ok((source, true, target));
        }
        self.word("becomes")?;
        let target = self.upper("a state name")?;
        Ok((source, false, target))
    }

    /// A transition as it is named: its trigger and what it does to its
    /// source, without its condition and effects.
    pub(super) fn transition_named(&mut self) -> Result<(Name, Way, Ident, Ident), Error> {
        let (event, way) = self.trigger()?;
        self.punct(Tok::Comma)?;
        let (source, stays, target) = self.moves()?;
        Ok((event, Way { stays, ..way }, source, target))
    }

    /// `N UNIT` after `after`: its milliseconds, and where `after` is.
    pub(crate) fn tuml_duration(&mut self) -> Result<(i64, Pos), Error> {
        let pos = self.tokens[self.i.saturating_sub(1)].pos;
        let n: i64 = match self.peek().clone() {
            Tok::Number(n) if !n.contains('.') => {
                self.bump();
                n.parse()
                    .map_err(|_| Error::at(pos, "this duration is too long"))?
            }
            _ => {
                return self.error("a whole number of milliseconds, seconds, minutes or hours");
            }
        };
        let unit_pos = self.pos();
        let unit = match self.peek().clone() {
            Tok::Word(w) => w,
            _ => return self.error("a unit: milliseconds, seconds, minutes or hours"),
        };
        let Some(ms) = super::super::names::unit_ms(&unit, n) else {
            return Err(Error::at(
                unit_pos,
                format!(
                    "expected a unit (\"{}\"), found \"{unit}\"",
                    if n == 1 {
                        "millisecond\", \"second\", \"minute\" or \"hour"
                    } else {
                        "milliseconds\", \"seconds\", \"minutes\" or \"hours"
                    }
                ),
            ));
        };
        self.bump();
        if n < 1 {
            return Err(Error::at(
                pos,
                "a timed transition waits at least 1 millisecond",
            ));
        }
        let ms = ms.ok_or_else(|| Error::at(pos, "a timed transition waits at most 100 hours"))?;
        Ok((ms, pos))
    }
}
