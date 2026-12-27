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

/// The identifier of a transition: `Pump.Control[Idle->Running on start]`,
/// or for a timed one `Pump.Control[Alarmed->Idle after 30 seconds]`.
pub fn transition_id(
    machine: &str,
    source: &str,
    target: &str,
    event: &str,
    after: Option<i64>,
) -> String {
    match after {
        Some(ms) => format!("{machine}[{source}->{target} after {}]", duration_words(ms)),
        None => format!("{machine}[{source}->{target} on {event}]"),
    }
}

/// How a transition is introduced: `on start` or `after 30 seconds`.
pub fn trigger_words(event: &str, after: Option<i64>) -> String {
    match after {
        Some(ms) => format!("after {}", duration_words(ms)),
        None => format!("on {}", words(event)),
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
