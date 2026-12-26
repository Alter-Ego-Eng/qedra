//! Whether a text is in the language of a grammar (step 54e): the check
//! that printed output reads back. A generic recognizer, slow but complete
//! for grammars without left recursion: each rule gives every position it
//! can end at, memoised per rule and position.
//!
//! The lexer is C-like: names (`NAME`, a letter then letters, digits or
//! underscores), natural numbers (`NATURAL`) and numbers with a fraction
//! (`REAL`), text in double quotes
//! (`STRING`), documentation comments `/** … */` (`DOCUMENTATION`), and
//! the punctuation the grammar's words use, longest first. A name that is
//! a word of the grammar is that word, not a `NAME`.

use std::collections::{BTreeMap, BTreeSet};

use crate::grammars::{PrintingGrammar, Term};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    /// A word of the grammar, or punctuation.
    Word(String),
    /// A value of a class of words.
    Of(&'static str),
}

/// Ok when `text` is in the language of `g` from the rule `start`;
/// otherwise where reading stops.
pub fn recognize(g: &PrintingGrammar, start: &str, text: &str) -> Result<(), String> {
    let g = &*super::printing::as_printed(g);
    let mut words = BTreeSet::new();
    for r in &g.rules {
        literals(&r.body, &mut words);
    }
    let tokens = lex(text, &words)?;
    let rules: BTreeMap<&str, &Term> = g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect();
    let body: &Term = *rules.get(start).ok_or(format!("no rule {start}"))?;
    let mut r = Reader {
        rules,
        tokens: &tokens,
        memo: BTreeMap::new(),
        furthest: 0,
    };
    let ends = r.ends(body, 0);
    if ends.contains(&tokens.len()) {
        Ok(())
    } else {
        Err(format!(
            "the text does not read from {start}: stopped at token {} of {}{}",
            r.furthest,
            tokens.len(),
            tokens
                .get(r.furthest)
                .map(|(t, line)| format!(" ({}, line {line})", show(t)))
                .unwrap_or_default()
        ))
    }
}

fn show(t: &Tok) -> String {
    match t {
        Tok::Word(w) => format!("\"{w}\""),
        Tok::Of(c) => c.to_string(),
    }
}

fn literals(t: &Term, out: &mut BTreeSet<String>) {
    match t {
        Term::Literal { text } => {
            out.insert(text.clone());
        }
        Term::Sequence { items } => items.iter().for_each(|x| literals(x, out)),
        Term::Alternatives { options } => options.iter().for_each(|x| literals(x, out)),
        Term::Optional { term } | Term::Repetition { term } | Term::Assignment { term, .. } => {
            literals(term, out)
        }
        Term::Lexeme { .. }
        | Term::RuleRef { .. }
        | Term::Case { .. }
        | Term::Layout { .. }
        | Term::Expectation { .. } => {}
    }
}

fn lex(text: &str, words: &BTreeSet<String>) -> Result<Vec<(Tok, usize)>, String> {
    let mut punctuation: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| !w.starts_with(|c: char| c.is_ascii_alphanumeric()))
        .collect();
    punctuation.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut line) = (0, 1);
    let mut out = Vec::new();
    let rest = |i: usize| chars[i..].iter().collect::<String>();
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if rest(i).starts_with("/**") {
            let from = line;
            let mut j = i + 3;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                if chars[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            if j + 1 >= chars.len() {
                return Err(format!(
                    "line {from}: a documentation comment is not closed"
                ));
            }
            i = j + 2;
            out.push((Tok::Of("DOCUMENTATION"), from));
        } else if c == '\'' {
            // An unrestricted name (`'+'`): a name.
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '\'' {
                j += if chars[j] == '\\' { 2 } else { 1 };
            }
            if j >= chars.len() {
                return Err(format!("line {line}: a quoted name is not closed"));
            }
            i = j + 1;
            out.push((Tok::Of("NAME"), line));
        } else if c == '"' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '"' {
                j += if chars[j] == '\\' { 2 } else { 1 };
            }
            if j >= chars.len() {
                return Err(format!("line {line}: text is not closed"));
            }
            i = j + 1;
            out.push((Tok::Of("STRING"), line));
        } else if c.is_ascii_digit() {
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            // `2.5` is one number; `0..1` is two numbers and a range.
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                out.push((Tok::Of("REAL"), line));
            } else {
                out.push((Tok::Of("NATURAL"), line));
            }
        } else if c.is_ascii_alphabetic() || c == '_' {
            let from = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let w: String = chars[from..i].iter().collect();
            let t = if words.contains(&w) {
                Tok::Word(w)
            } else {
                Tok::Of("NAME")
            };
            out.push((t, line));
        } else {
            let r = rest(i);
            let Some(p) = punctuation.iter().find(|p| r.starts_with(**p)) else {
                return Err(format!("line {line}: unexpected {c:?}"));
            };
            i += p.chars().count();
            out.push((Tok::Word(p.to_string()), line));
        }
    }
    Ok(out)
}

struct Reader<'a> {
    rules: BTreeMap<&'a str, &'a Term>,
    tokens: &'a [(Tok, usize)],
    memo: BTreeMap<(&'a str, usize), BTreeSet<usize>>,
    furthest: usize,
}

impl<'a> Reader<'a> {
    /// Every position `t` can end at when it starts at `at`.
    fn ends(&mut self, t: &'a Term, at: usize) -> BTreeSet<usize> {
        let one = |ok: bool, me: &mut Self| {
            if ok {
                me.furthest = me.furthest.max(at + 1);
                BTreeSet::from([at + 1])
            } else {
                BTreeSet::new()
            }
        };
        match t {
            Term::Literal { text } => {
                let ok = matches!(self.tokens.get(at), Some((Tok::Word(w), _)) if w == text);
                one(ok, self)
            }
            Term::Lexeme { class } => {
                let ok = matches!(self.tokens.get(at), Some((Tok::Of(c), _)) if c == class);
                one(ok, self)
            }
            Term::Case { .. } | Term::Layout { .. } | Term::Expectation { .. } => {
                BTreeSet::from([at])
            }
            Term::Assignment { term, .. } => self.ends(term, at),
            Term::RuleRef { rule } => {
                let Some((name, body)) = self.rules.get_key_value(rule.as_str()) else {
                    return BTreeSet::new();
                };
                let (name, body) = (*name, *body);
                if let Some(e) = self.memo.get(&(name, at)) {
                    return e.clone();
                }
                // A rule entered again at the same position (left
                // recursion) reads nothing more.
                self.memo.insert((name, at), BTreeSet::new());
                let e = self.ends(body, at);
                self.memo.insert((name, at), e.clone());
                e
            }
            Term::Sequence { items } => {
                let mut now = BTreeSet::from([at]);
                for x in items {
                    let mut next = BTreeSet::new();
                    for p in now {
                        next.extend(self.ends(x, p));
                    }
                    now = next;
                    if now.is_empty() {
                        break;
                    }
                }
                now
            }
            Term::Alternatives { options } => {
                let mut all = BTreeSet::new();
                for x in options {
                    all.extend(self.ends(x, at));
                }
                all
            }
            Term::Optional { term } => {
                let mut e = self.ends(term, at);
                e.insert(at);
                e
            }
            Term::Repetition { term } => {
                let mut all = BTreeSet::from([at]);
                let mut frontier = vec![at];
                while let Some(p) = frontier.pop() {
                    for e in self.ends(term, p) {
                        if all.insert(e) {
                            frontier.push(e);
                        }
                    }
                }
                all
            }
        }
    }
}
