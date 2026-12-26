//! Text formats in the notation of regular expressions, for every target
//! (`A RunId is text written as an uppercase letter then "-" then 2
//! digits.`). The notation is the subset that RE2, Rust's `regex`,
//! PostgreSQL's advanced regular expressions, Python's `re` and ECMAScript
//! (JSON Schema, with or without the `u` flag) read alike: escaped
//! characters only where they are special, bracket expressions with `-`
//! last, groups as `(?:…)`, counts as `?`, `*`, `+` and `{n,m}`. No back
//! references or look-around: an automaton decides it in linear time.
//!
//! Letters are the 26 of the Latin alphabet and digits `0` to `9` on every
//! target; `character` is any character but a line break.

use qed_model::ir::{CharacterKind, Model, Pattern, TextFormat};

/// The pattern as a regular expression, not anchored: a target matches it
/// against the whole text (`re.fullmatch`, or `^(?:…)$`).
pub fn regex(p: &Pattern) -> String {
    match p {
        Pattern::PatternText { text } => text.chars().map(escape).collect(),
        Pattern::PatternCharacters { kinds, others } => characters(kinds, others.as_deref()),
        Pattern::PatternRepeat {
            pattern,
            minimum,
            maximum,
        } => {
            let inner = regex(pattern);
            let atom = if single(pattern) {
                inner
            } else {
                format!("(?:{inner})")
            };
            let count = match (*minimum, *maximum) {
                (0, Some(1)) => "?".to_string(),
                (0, None) => "*".to_string(),
                (1, None) => "+".to_string(),
                (n, None) => format!("{{{n},}}"),
                (n, Some(m)) if n == m => format!("{{{n}}}"),
                (n, Some(m)) => format!("{{{n},{m}}}"),
            };
            atom + &count
        }
        Pattern::PatternSequence { parts } => parts.iter().map(regex).collect(),
        Pattern::PatternChoice { choices } => {
            let alts: Vec<String> = choices.iter().map(regex).collect();
            format!("(?:{})", alts.join("|"))
        }
    }
}

/// The pattern anchored at both ends: `^(?:…)$`, for targets that search
/// (JSON Schema, PostgreSQL, Rust's `regex`).
pub fn anchored(p: &Pattern) -> String {
    format!("^(?:{})$", regex(p))
}

/// Whether the regular expression of `p` is one character or a group,
/// which a count follows without parentheses.
fn single(p: &Pattern) -> bool {
    match p {
        Pattern::PatternText { text } => text.chars().count() == 1,
        Pattern::PatternCharacters { .. } | Pattern::PatternChoice { .. } => true,
        Pattern::PatternRepeat { .. } | Pattern::PatternSequence { .. } => false,
    }
}

/// A character outside brackets: escaped when it is special somewhere.
fn escape(c: char) -> String {
    match c {
        '\\' | '^' | '$' | '.' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}' => {
            format!("\\{c}")
        }
        '\n' => "\\n".to_string(),
        '\t' => "\\t".to_string(),
        _ => c.to_string(),
    }
}

/// A bracket expression: the kinds as ranges, the other characters escaped
/// where brackets make them special, `-` last.
fn characters(kinds: &[CharacterKind], others: Option<&str>) -> String {
    if kinds.contains(&CharacterKind::Any) {
        return "[^\\n]".to_string();
    }
    let mut out = String::from("[");
    let has = |k| kinds.contains(&k);
    if has(CharacterKind::Digit) {
        out.push_str("0-9");
    }
    let (upper, lower) = (
        has(CharacterKind::Letter) || has(CharacterKind::Uppercase),
        has(CharacterKind::Letter) || has(CharacterKind::Lowercase),
    );
    if upper {
        out.push_str("A-Z");
    }
    if lower {
        out.push_str("a-z");
    }
    let mut dash = false;
    let mut seen = Vec::new();
    for c in others.unwrap_or("").chars() {
        if seen.contains(&c) {
            continue;
        }
        seen.push(c);
        match c {
            '-' => dash = true,
            '\\' | ']' | '[' | '^' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    if dash {
        out.push('-');
    }
    out.push(']');
    out
}

/// The fewest characters a text the pattern matches has.
pub fn shortest(p: &Pattern) -> i64 {
    match p {
        Pattern::PatternText { text } => text.chars().count() as i64,
        Pattern::PatternCharacters { .. } => 1,
        Pattern::PatternRepeat {
            pattern, minimum, ..
        } => minimum.max(&0) * shortest(pattern),
        Pattern::PatternSequence { parts } => parts.iter().map(shortest).sum(),
        Pattern::PatternChoice { choices } => choices.iter().map(shortest).min().unwrap_or(0),
    }
}

/// The most characters a text the pattern matches has; `None`: no limit.
pub fn longest(p: &Pattern) -> Option<i64> {
    match p {
        Pattern::PatternText { text } => Some(text.chars().count() as i64),
        Pattern::PatternCharacters { .. } => Some(1),
        Pattern::PatternRepeat {
            pattern, maximum, ..
        } => match (maximum, longest(pattern)) {
            (_, Some(0)) => Some(0),
            (Some(m), Some(l)) => Some(m * l),
            _ => None,
        },
        Pattern::PatternSequence { parts } => parts.iter().map(longest).sum(),
        Pattern::PatternChoice { choices } => choices
            .iter()
            .map(longest)
            .try_fold(0, |a, b| Some(a.max(b?))),
    }
}

/// The largest count written in the pattern (`{n,m}`): some engines bound
/// it (PostgreSQL: 255).
pub fn largest_count(p: &Pattern) -> i64 {
    match p {
        Pattern::PatternRepeat {
            pattern,
            minimum,
            maximum,
        } => (*minimum)
            .max(maximum.unwrap_or(0))
            .max(largest_count(pattern)),
        Pattern::PatternSequence { parts } => parts.iter().map(largest_count).max().unwrap_or(0),
        Pattern::PatternChoice { choices } => choices.iter().map(largest_count).max().unwrap_or(0),
        _ => 0,
    }
}

/// A kind of text and the pattern its texts are written as.
pub struct Format<'m> {
    pub kind: &'m TextFormat,
    pub pattern: &'m Pattern,
}

/// The format of the model named `id`: a kind of text that has a pattern.
pub fn find<'m>(model: &'m Model, id: &str) -> Option<Format<'m>> {
    let kind = model.formats.iter().find(|f| f.id == id)?;
    let pattern = kind.pattern.as_ref()?;
    Some(Format { kind, pattern })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Pattern {
        Pattern::PatternText { text: t.into() }
    }

    fn chars(kinds: Vec<CharacterKind>, others: Option<&str>) -> Pattern {
        Pattern::PatternCharacters {
            kinds,
            others: others.map(str::to_string),
        }
    }

    fn repeat(p: Pattern, minimum: i64, maximum: Option<i64>) -> Pattern {
        Pattern::PatternRepeat {
            pattern: Box::new(p),
            minimum,
            maximum,
        }
    }

    #[test]
    fn run_ids() {
        let p = Pattern::PatternSequence {
            parts: vec![
                chars(vec![CharacterKind::Uppercase], None),
                text("-"),
                repeat(chars(vec![CharacterKind::Digit], None), 2, Some(2)),
            ],
        };
        assert_eq!(regex(&p), "[A-Z]-[0-9]{2}");
        assert_eq!(anchored(&p), "^(?:[A-Z]-[0-9]{2})$");
        assert_eq!((shortest(&p), longest(&p)), (4, Some(4)));
    }

    #[test]
    fn paths() {
        let segment = repeat(
            chars(
                vec![CharacterKind::Letter, CharacterKind::Digit],
                Some("_-."),
            ),
            1,
            Some(64),
        );
        let p = Pattern::PatternSequence {
            parts: vec![
                segment.clone(),
                repeat(
                    Pattern::PatternSequence {
                        parts: vec![text("/"), segment],
                    },
                    0,
                    None,
                ),
            ],
        };
        assert_eq!(regex(&p), "[0-9A-Za-z_.-]{1,64}(?:/[0-9A-Za-z_.-]{1,64})*");
        assert_eq!((shortest(&p), longest(&p)), (1, None));
        assert_eq!(largest_count(&p), 64);
    }

    #[test]
    fn specials() {
        assert_eq!(regex(&text("a.b(c)")), "a\\.b\\(c\\)");
        assert_eq!(regex(&chars(Vec::new(), Some("]-^\\"))), "[\\]\\^\\\\-]");
        assert_eq!(
            regex(&repeat(text("ab"), 0, Some(1))),
            "(?:ab)?",
            "a text of two characters is grouped"
        );
        let choice = Pattern::PatternChoice {
            choices: vec![text("http"), text("https")],
        };
        assert_eq!(regex(&choice), "(?:http|https)");
        assert_eq!((shortest(&choice), longest(&choice)), (4, Some(5)));
        assert_eq!(regex(&chars(vec![CharacterKind::Any], None)), "[^\\n]");
    }
}
