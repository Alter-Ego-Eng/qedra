//! How deep the sentences of a text nest, from its tokens alone: the parsers
//! recurse with a sentence, so a text from outside is measured before it is
//! read (step 60a).

use super::Pos;
use super::lexer::{Tok, tokenize_in};

/// Words that nest a value or a condition in another.
const NESTING: [&str; 17] = [
    "and",
    "or",
    "not",
    "of",
    "if",
    "otherwise",
    "each",
    "that",
    "plus",
    "minus",
    "times",
    "negative",
    "divided",
    "by",
    "to",
    "than",
    "whether",
];

/// Where a sentence first nests more than `most` deep: its open parentheses,
/// with its operators and the words that nest, each item of a list on its
/// own. It says more than the parsers recurse, never less.
pub fn nests_beyond(text: &str, patch: bool, most: usize) -> Option<Pos> {
    // A text without tokens is refused where it is read.
    let tokens = tokenize_in(text, patch).ok()?;
    let (mut open, mut words, mut line) = (0usize, 0usize, 0);
    for t in &tokens {
        match &t.tok {
            Tok::LParen | Tok::Call(_) => open += 1,
            Tok::RParen => open = open.saturating_sub(1),
            // An item of a list is the first of its line.
            Tok::Period => (open, words) = (0, 0),
            Tok::Dash if t.pos.line != line => (open, words) = (0, 0),
            Tok::Dash | Tok::Op(_) | Tok::Super(_) => words += 1,
            Tok::Word(w) if NESTING.contains(&w.as_str()) => words += 1,
            _ => {}
        }
        line = t.pos.line;
        if open + words > most {
            return Some(t.pos);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_measured_and_a_long_list_is_not() {
        let deep = format!("Rule \"r\" for a Box:\n  {}the size.\n", "(".repeat(20));
        let pos = nests_beyond(&deep, false, 10).unwrap();
        assert_eq!((pos.line, pos.column), (2, 13));
        assert_eq!(nests_beyond(&deep, false, 20), None);
        let list = "  - note: text of at most 9 characters\n".repeat(2000);
        assert_eq!(nests_beyond(&list, false, 10), None);
        let points = format!("  - points: {}.\n", "(1, 2), ".repeat(2000));
        assert_eq!(nests_beyond(&points, false, 10), None);
    }
}
