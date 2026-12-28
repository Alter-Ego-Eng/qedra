//! The classes of words a text is read by: those every grammar has, and
//! those it defines.

use qed_model::grammar::step_text;
use qed_model::grammar::words::{Words, pattern};
use qed_model::grammars::PrintingGrammar;

/// How the words of a class are read.
#[derive(Debug, Clone)]
pub(super) enum Kind {
    /// The longest word of a pattern, as it is written.
    Pattern(Words),
    /// `"…"`, a backslash before a quote, a backslash and `n` (`STRING`).
    Quoted,
    /// `'…'`, a quote inside doubled (`SQL_STRING`).
    Doubled,
    /// `'…'` of a STEP file, with its escapes (`STEP_STRING`).
    Step,
    /// From a bracket to the one that closes it, as it is written
    /// (`ENCLOSED`): a part the metamodel does not describe.
    Enclosed,
}

#[derive(Debug, Clone)]
pub(super) struct Class {
    pub name: String,
    pub kind: Kind,
}

/// The classes every grammar has whose words are a pattern's.
const PATTERNS: [(&str, &str); 4] = [
    (
        "WORD",
        "one or more letters or digits or characters of \"_\"",
    ),
    ("NATURAL", "one or more digits"),
    ("INTEGER", "an optional \"-\" then one or more digits"),
    (
        "DECIMAL",
        "an optional \"-\" then one or more digits then an optional (\".\" then one or more digits)",
    ),
];

impl Class {
    /// The class of that name, as `g` or every grammar defines it.
    pub fn of(g: &PrintingGrammar, name: &str) -> Result<Class, String> {
        let kind = match name {
            "STRING" => Kind::Quoted,
            "SQL_STRING" => Kind::Doubled,
            "STEP_STRING" => Kind::Step,
            "ENCLOSED" => Kind::Enclosed,
            _ => {
                let own = g.classes.iter().find(|c| c.name == name);
                let of = own
                    .map(|c| c.pattern.as_str())
                    .or_else(|| PATTERNS.iter().find(|(n, _)| *n == name).map(|(_, p)| *p));
                let of = of.ok_or_else(|| {
                    format!(
                        "the class {name} cannot be read: define it before the first rule, `? class {name} written as … ?`"
                    )
                })?;
                let words = Words::new(&pattern(of)?)?;
                if words.may_be_empty() {
                    return Err(format!("a word of the class {name} may be empty"));
                }
                Kind::Pattern(words)
            }
        };
        Ok(Class {
            name: name.to_string(),
            kind,
        })
    }

    /// Whether a word of the class may begin with `c`.
    pub fn begins(&self, c: char) -> bool {
        match &self.kind {
            Kind::Pattern(w) => w.begins(c),
            Kind::Quoted => c == '"',
            Kind::Doubled | Kind::Step => c == '\'',
            Kind::Enclosed => "([{".contains(c),
        }
    }

    /// Whether `word` is a word of the class.
    pub fn holds(&self, word: &str) -> bool {
        match &self.kind {
            Kind::Pattern(w) => w.holds(word),
            _ => word.chars().next().is_some_and(|c| self.begins(c)),
        }
    }

    /// Whether the next word may be of either class.
    pub fn overlaps(&self, other: &Class) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Pattern(a), Kind::Pattern(b)) => a.shared(b).is_some(),
            (Kind::Pattern(_), _) => "\"'([{".chars().any(|c| self.begins(c) && other.begins(c)),
            (_, Kind::Pattern(_)) => other.overlaps(self),
            (Kind::Doubled | Kind::Step, Kind::Doubled | Kind::Step) => true,
            _ => self.name == other.name,
        }
    }
}

/// How a text in quotes writes what cannot stand in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quotes {
    Backslash,
    Doubled,
    Step,
}

/// How long a text in quotes is, from its first quote; none when it is not
/// closed.
pub(super) fn quoted(text: &str, quotes: Quotes) -> Option<usize> {
    let doubled = match quotes {
        Quotes::Step => return step_text::length(text),
        q => q == Quotes::Doubled,
    };
    let bytes = text.as_bytes();
    let quote = *bytes.first()?;
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if !doubled => i += 2,
            b if b == quote => {
                if doubled && bytes.get(i + 1) == Some(&quote) {
                    i += 2;
                } else {
                    return Some(i + 1);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// What a text in quotes says.
pub(super) fn unquoted(text: &str, quotes: Quotes) -> String {
    let inner = &text[1..text.len() - 1];
    match quotes {
        Quotes::Doubled => return inner.replace("''", "'"),
        Quotes::Step => return step_text::said(inner),
        Quotes::Backslash => {}
    }
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some(c) => c,
                None => '\\',
            },
            c => c,
        });
    }
    out
}
