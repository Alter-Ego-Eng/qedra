//! Conversion between readable names ("item count") and IR names ("itemCount").
//! Name words are lowercase ASCII letters and digits, so the mapping is a bijection.

/// `["item", "count"]` -> `"itemCount"`.
pub fn camel(words: &[String]) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i == 0 {
            out.push_str(w);
        } else {
            let mut cs = w.chars();
            if let Some(c) = cs.next() {
                out.push(c.to_ascii_uppercase());
                out.extend(cs);
            }
        }
    }
    out
}

/// `"itemCount"` -> `"item count"`.
pub fn words(camel: &str) -> String {
    let mut out = String::new();
    for c in camel.chars() {
        if c.is_ascii_uppercase() {
            out.push(' ');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A valid name word: starts with a lowercase letter, then lowercase letters or digits.
pub fn is_valid_word(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_lowercase())
        && w.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// The last segment of a qualified id: `Order.itemCount` -> `itemCount`.
pub fn last_segment(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// `text` with the word (or words) `from` replaced by `to`, on word
/// boundaries.
pub fn replace_word(text: &str, from: &str, to: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in text.match_indices(from) {
        let e = i + from.len();
        if i < last {
            continue;
        }
        let bounded = (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && (e == b.len() || !b[e].is_ascii_alphanumeric());
        if bounded {
            out.push_str(&text[last..i]);
            out.push_str(to);
            last = e;
        }
    }
    out.push_str(&text[last..]);
    out
}

/// The event of timed transitions (`after 30 seconds, …`), as an IR name:
/// `time passes`, with the milliseconds elapsed.
pub const TICK: &str = "timePasses";

/// The longest delay of a timed transition: 100 hours, in milliseconds.
pub const LONGEST: i64 = 360_000_000;

/// The units of durations, with their milliseconds, largest first.
pub const UNITS: &[(&str, &str, i64)] = &[
    ("hour", "hours", 3_600_000),
    ("minute", "minutes", 60_000),
    ("second", "seconds", 1000),
    ("millisecond", "milliseconds", 1),
];

/// The milliseconds of `n` `unit` (singular exactly when `n` is 1): `None`
/// when `unit` is not that unit's spelling, `Some(None)` when too long.
pub fn unit_ms(unit: &str, n: i64) -> Option<Option<i64>> {
    UNITS
        .iter()
        .find(|(one, many, _)| *(if n == 1 { one } else { many }) == unit)
        .map(|(_, _, ms)| n.checked_mul(*ms).filter(|v| *v <= LONGEST))
}

/// A duration in its canonical words: the largest unit that divides it
/// exactly (`30 seconds`, `1 minute`, `1500 milliseconds`).
pub fn duration_words(ms: i64) -> String {
    let (one, many, size) = UNITS
        .iter()
        .find(|(_, _, size)| ms % size == 0)
        .copied()
        .unwrap_or(("millisecond", "milliseconds", 1));
    let n = ms / size;
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The event of a transition that happens when its source is finished
/// (`when finished, …`), as an IR name.
pub const FINISHED: &str = "finished";

/// When a transition happens and whether it leaves its source, beside its
/// event and its states: part of what tells it from the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Way {
    /// `after 30 seconds`: the milliseconds of a timed transition.
    pub after: Option<i64>,
    /// `when finished`.
    pub completion: bool,
    /// `Running stays`, or `Running stays and moves to Delivering`.
    pub stays: bool,
}

impl Way {
    /// That of a transition of the IR.
    pub fn of(t: &crate::ir::Transition) -> Way {
        Way {
            after: t.after,
            completion: t.completion,
            stays: t.stays,
        }
    }
}

/// The identifier of the examples of an operation or of a kind of text, by
/// the identifier of either: `examples.faultMargin`.
pub fn examples_id(of: &str) -> String {
    format!("examples.{of}")
}

/// The identifier of a scenario from its name as written: `a second patch`
/// is `scenario.aSecondPatch`.
pub fn scenario_id(name: &str) -> String {
    let words: Vec<String> = name.split(' ').map(str::to_string).collect();
    format!("scenario.{}", camel(&words))
}

/// The identifier of a transition: `Pump.Control[Idle->Running on start]`,
/// `Pump.Control[Alarmed->Idle after 30 seconds]` for a timed one,
/// `Pump.Control[Running->Idle when finished]` for one of a finished state,
/// and `Pump.Control[Running stays on adjust]` or `Pump.Control[Running
/// stays->Delivering on skip]` for one that does not leave its source.
pub fn transition_id(machine: &str, source: &str, target: &str, event: &str, way: Way) -> String {
    let ends = match (way.stays, source == target) {
        (false, _) => format!("{source}->{target}"),
        (true, true) => format!("{source} stays"),
        (true, false) => format!("{source} stays->{target}"),
    };
    match way.after {
        Some(ms) => format!("{machine}[{ends} after {}]", duration_words(ms)),
        None if way.completion => format!("{machine}[{ends} when finished]"),
        None => format!("{machine}[{ends} on {event}]"),
    }
}

/// A transition by its identifier (`Pump.Therapy[Running->Paused on
/// pause]`), as it is written without its condition and effects: `on pause,
/// Running becomes Paused`.
pub fn transition_words(id: &str) -> Option<String> {
    let inner = id.split_once('[')?.1.strip_suffix(']')?;
    let at = [" on ", " after ", " when finished"]
        .iter()
        .filter_map(|m| inner.find(m))
        .min()?;
    let (ends, trigger) = (&inner[..at], inner[at..].trim());
    let trigger = match trigger.strip_prefix("on ") {
        Some(event) => format!("on {}", words(event)),
        None => trigger.to_string(),
    };
    let moves = match (ends.split_once("->"), ends.strip_suffix(" stays")) {
        (Some((from, to)), _) => match from.strip_suffix(" stays") {
            Some(from) => format!("{from} stays and moves to {to}"),
            None => format!("{from} becomes {to}"),
        },
        (None, Some(from)) => format!("{from} stays"),
        _ => return None,
    };
    Some(format!("{trigger}, {moves}"))
}

/// How a transition is introduced: `on start`, `after 30 seconds` or `when
/// finished`.
pub fn trigger_words(event: &str, way: Way) -> String {
    match way.after {
        Some(ms) => format!("after {}", duration_words(ms)),
        None if way.completion => "when finished".to_string(),
        None => format!("on {}", words(event)),
    }
}

/// What a transition does to its source: `Idle becomes Running`, `Running
/// stays` or `Running stays and moves to Delivering`.
pub fn move_words(source: &str, target: &str, way: Way) -> String {
    match (way.stays, source == target) {
        (false, _) => format!("{source} becomes {target}"),
        (true, true) => format!("{source} stays"),
        (true, false) => format!("{source} stays and moves to {target}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_and_words_are_inverse() {
        let ws: Vec<String> = ["paid", "amount", "2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(camel(&ws[..2]), "paidAmount");
        assert_eq!(words("paidAmount"), "paid amount");
        assert_eq!(
            words(&camel(&["ir".into(), "version".into()])),
            "ir version"
        );
    }
}
