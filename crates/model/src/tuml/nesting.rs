//! How deep the sentences of a text nest, from its tokens alone: the parsers
//! recurse with a sentence, so a text is measured before it is read (steps
//! 60a, 60b).

use super::lexer::{Tok, Token, tokenize_unmeasured};
use super::{Error, Pos};

/// The deepest a sentence may nest: more is refused where a text is read, for
/// a stack that overflows cannot be caught. A caller that takes texts from
/// outside may ask for less ([`nests_beyond`]); one that reads to this depth
/// needs a large stack (the `qed` command has 256 MB).
pub const NESTING: usize = 1000;

/// Words that nest a value or a condition in another.
const NESTS: [&str; 17] = [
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
    beyond(&tokenize_unmeasured(text, patch).ok()?, most)
}

/// The tokens, unless a sentence nests more than [`NESTING`] deep.
pub(super) fn within(tokens: Vec<Token>) -> Result<Vec<Token>, Error> {
    match beyond(&tokens, NESTING) {
        None => Ok(tokens),
        Some(pos) => Err(Error::at(
            pos,
            format!(
                "the sentence nests more than {NESTING} deep: write it as several rules or \
                 derived values"
            ),
        )),
    }
}

fn beyond(tokens: &[Token], most: usize) -> Option<Pos> {
    let (mut open, mut words, mut line) = (0usize, 0usize, 0);
    // Whether a `-` here begins a negative number of a list, which nests nothing.
    let mut first = false;
    for t in tokens {
        match &t.tok {
            Tok::Dash if first => {}
            Tok::LParen | Tok::Call(_) => open += 1,
            Tok::RParen => open = open.saturating_sub(1),
            // An item of a list is the first of its line.
            Tok::Period => (open, words) = (0, 0),
            Tok::Dash if t.pos.line != line => (open, words) = (0, 0),
            Tok::Dash | Tok::Op(_) | Tok::Super(_) => words += 1,
            Tok::Word(w) if NESTS.contains(&w.as_str()) => words += 1,
            _ => {}
        }
        first = matches!(t.tok, Tok::LParen | Tok::Comma);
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
        let points = format!("  - points: {}.\n", "(-1, 2), -3, ".repeat(2000));
        assert_eq!(nests_beyond(&points, false, 10), None);
    }

    /// Refused where it is read, by whoever reads it; just within, it is
    /// read and printed.
    #[test]
    fn a_text_is_read_and_printed_as_deep_as_it_may_nest() {
        let work = || {
            let rule = |condition: String| {
                format!(
                    "Model M, version 1.\n\nA Box has:\n  - level: integer from 0 to 9, initially 0\n  - lid: boolean, initially false\n\nRule \"r\" for a Box:\n  {condition}.\n"
                )
            };
            let ands = |n| rule(vec!["the level is at most 3"; n].join(" and "));
            let mut value = String::from("0");
            for _ in 0..180 {
                value = format!("(1 if the lid is equal to true, otherwise {value})");
            }
            for text in [ands(400), rule(format!("the level is at least {value}"))] {
                let model = super::super::parse(&text).unwrap();
                let printed = super::super::print(&model).unwrap();
                assert_eq!(super::super::parse(&printed).unwrap(), model);
            }
            let deep = ands(100_000);
            let error = super::super::parse(&deep).unwrap_err();
            assert!(error.message.contains("nests more than 1000"), "{error}");
            assert_eq!(super::super::syntax_problems(&deep, false).len(), 1);
        };
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(work)
            .unwrap()
            .join()
            .unwrap();
    }
}
