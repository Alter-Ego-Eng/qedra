//! State machines (states, triggers, transitions, calls) and associations.

use super::*;

/// The event of a timed transition, whose `after` is at `pos`.
pub(super) fn time_passes(pos: Pos) -> Name {
    Name {
        words: vec!["time".to_string(), "passes".to_string()],
        pos,
    }
}

impl<'t> Parser<'t> {
    /// `on EVENT` or `after N UNIT` (a timed transition, whose event is
    /// `time passes`): the event and, for a timed transition, its milliseconds.
    pub(super) fn trigger(&mut self) -> Result<(Name, Option<i64>), Error> {
        if self.eat_word("after") {
            let (ms, pos) = self.tuml_duration()?;
            return Ok((time_passes(pos), Some(ms)));
        }
        self.word("on")?;
        Ok((self.name("an event name")?, None))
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
