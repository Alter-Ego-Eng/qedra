//! The exports of a grammar for an LLM that thinks first (step 63b): free
//! text, then the delimiter line (`tuml::reply::DELIMITER`), then the
//! constrained text and nothing else. The first line that is the delimiter
//! ends the free text, as `tuml::reply::extract` reads it: here no line of
//! the free text can be the delimiter, there the first one found is it.

use super::{G, gbnf, lark, quote};
use crate::tuml::reply::{DELIMITER, SPACES};

/// A pattern over the characters of a line, written in each format.
#[derive(Debug, Clone)]
enum P {
    /// Characters as they are.
    Text(String),
    /// One of [`SPACES`], any number of times.
    Spaces,
    /// A character that is none of these, nor a line break.
    NotOf(Vec<char>),
    /// The rest of the line, whatever it is.
    Rest,
    Seq(Vec<P>),
    Alt(Vec<P>),
    Opt(Box<P>),
}

/// A line that is not `delimiter`, without its line break: it leaves the
/// delimiter at one of its characters, or goes on after it.
fn other_line(delimiter: &str) -> P {
    let after = P::Seq(vec![P::Spaces, P::NotOf(SPACES.to_vec()), P::Rest]);
    let from = |rest: P, (i, c): (usize, char)| {
        let mut not = vec![c];
        if i == 0 {
            // The spaces before it are read already.
            not.extend(SPACES);
        }
        let leaves = P::Seq(vec![P::NotOf(not), P::Rest]);
        let follows = P::Seq(vec![P::Text(c.to_string()), rest]);
        let either = P::Alt(vec![leaves, follows]);
        // A line may end before the delimiter does.
        P::Opt(Box::new(either))
    };
    let chars: Vec<(usize, char)> = delimiter.chars().enumerate().collect();
    P::Seq(vec![P::Spaces, chars.into_iter().rev().fold(after, from)])
}

fn delimiter_line(delimiter: &str) -> P {
    P::Seq(vec![P::Spaces, P::Text(delimiter.to_string()), P::Spaces])
}

/// The characters of a class, escaped as both formats read them.
fn class(chars: &[char]) -> String {
    let escaped = |c: &char| match c {
        '\t' => "\\t".to_string(),
        '\r' => "\\r".to_string(),
        '\u{c}' => "\\x0C".to_string(),
        c => c.to_string(),
    };
    chars.iter().map(escaped).collect()
}

fn in_gbnf(p: &P) -> String {
    match p {
        P::Text(t) => quote(t),
        P::Spaces => format!("[{}]*", class(&SPACES)),
        P::NotOf(c) => format!("[^{}\\n]", class(c)),
        P::Rest => "[^\\n]*".into(),
        P::Seq(v) => v.iter().map(in_gbnf).collect::<Vec<_>>().join(" "),
        P::Alt(v) => v.iter().map(in_gbnf).collect::<Vec<_>>().join(" | "),
        P::Opt(x) => format!("( {} )?", in_gbnf(x)),
    }
}

/// As a regular expression without lookahead, which not every engine has.
fn in_regex(p: &P) -> String {
    match p {
        P::Text(t) => t.clone(),
        P::Spaces => format!("[{}]*", class(&SPACES)),
        P::NotOf(c) => format!("[^{}\\n]", class(c)),
        P::Rest => "[^\\n]*".into(),
        P::Seq(v) => v.iter().map(in_regex).collect(),
        P::Alt(v) => v.iter().map(in_regex).collect::<Vec<_>>().join("|"),
        P::Opt(x) => format!("(?:{})?", in_regex(x)),
    }
}

/// The start rule of an export, `head` and what it derives, and the rest.
fn with_start(export: &str, head: &str, start: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut found = false;
    for line in export.lines() {
        match line.strip_prefix(head).filter(|_| !found) {
            Some(derives) => {
                found = true;
                out += &start(derives);
            }
            None => out += line,
        }
        out.push('\n');
    }
    assert!(found, "an export has a start rule");
    out
}

/// [`gbnf`], after free text and the delimiter.
pub fn gbnf_after_free_text(rules: &[(&'static str, G)]) -> String {
    with_start(&gbnf(rules), "root ::= ", |derives| {
        format!(
            "root ::= ( free-line \"\\n\" )* delimiter \"\\n\" final-answer\n\
             free-line ::= {}\n\
             delimiter ::= {}\n\
             final-answer ::= {derives}",
            in_gbnf(&other_line(DELIMITER)),
            in_gbnf(&delimiter_line(DELIMITER)),
        )
    })
}

/// [`lark`], after free text and the delimiter, which are one token.
pub fn lark_after_free_text(rules: &[(&'static str, G)]) -> String {
    with_start(&lark(rules), "start: ", |derives| {
        format!(
            "start: FREE_TEXT final_answer\n\
             FREE_TEXT: /(?:{}\\n)*{}\\n/\n\
             final_answer: {derives}",
            in_regex(&other_line(DELIMITER)),
            in_regex(&delimiter_line(DELIMITER)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::{Start, rules};
    use crate::tuml::reply::is_delimiter;

    /// Where `p` can end in `text` when it begins at `at`.
    fn ends(p: &P, text: &[char], at: usize) -> Vec<usize> {
        let mut out = match p {
            P::Text(t) => {
                let t: Vec<char> = t.chars().collect();
                let found = text[at..].starts_with(&t);
                found.then_some(at + t.len()).into_iter().collect()
            }
            P::Spaces => {
                let n = text[at..].iter().take_while(|c| SPACES.contains(c)).count();
                (at..=at + n).collect()
            }
            P::NotOf(c) => {
                let ok = text.get(at).is_some_and(|x| !c.contains(x));
                ok.then_some(at + 1).into_iter().collect()
            }
            P::Rest => (at..=text.len()).collect(),
            P::Seq(v) => v.iter().fold(vec![at], |from, x| {
                from.iter().flat_map(|a| ends(x, text, *a)).collect()
            }),
            P::Alt(v) => v.iter().flat_map(|x| ends(x, text, at)).collect(),
            P::Opt(x) => [vec![at], ends(x, text, at)].concat(),
        };
        out.sort_unstable();
        out.dedup();
        out
    }

    fn whole(p: &P, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        ends(p, &text, 0).contains(&text.len())
    }

    /// Every line of up to six characters around a short delimiter: a line
    /// is free text exactly when it is not the delimiter.
    #[test]
    fn every_line_is_free_text_or_the_delimiter() {
        let (other, itself) = (other_line("ab c"), delimiter_line("ab c"));
        let mut lines = vec![String::new()];
        let mut from = 0;
        for _ in 0..6 {
            let to = lines.len();
            for i in from..to {
                for c in ['a', 'b', 'c', ' ', '\t', 'x'] {
                    lines.push(format!("{}{c}", lines[i]));
                }
            }
            from = to;
        }
        assert!(lines.len() > 50_000);
        for l in &lines {
            let is = l.trim_matches(SPACES) == "ab c";
            assert_eq!(whole(&itself, l), is, "{l:?}");
            assert_eq!(whole(&other, l), !is, "{l:?}");
        }
    }

    #[test]
    fn the_exports_and_the_reader_have_one_delimiter() {
        let (other, itself) = (other_line(DELIMITER), delimiter_line(DELIMITER));
        for l in [
            "Answer to qed:",
            "  Answer to qed: \t",
            "\u{c}Answer to qed:\r",
            "Answer to qed: Patch for Shop, version 1.",
            "**Answer to qed:**",
            "> Answer to qed:",
            "Answer to qed",
            "answer to qed:",
            "Answer  to qed:",
            "Answer to qed::",
            "\u{a0}Answer to qed:",
            "I will write \"Answer to qed:\" and then the patch.",
            "",
            "   ",
        ] {
            assert_eq!(whole(&itself, l), is_delimiter(l), "{l:?}");
            assert_eq!(whole(&other, l), !is_delimiter(l), "{l:?}");
        }
    }

    #[test]
    fn the_constrained_part_is_the_export_itself() {
        let rules = rules(Start::Patch, None);
        for (free, alone) in [
            (gbnf_after_free_text(&rules), gbnf(&rules)),
            (lark_after_free_text(&rules), lark(&rules)),
        ] {
            let missing: Vec<&str> = alone
                .lines()
                .filter(|l| !free.lines().any(|f| f == *l))
                .collect();
            assert_eq!(missing.len(), 1, "only the start rule: {missing:?}");
        }
    }
}
