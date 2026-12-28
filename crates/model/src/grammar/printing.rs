//! Grammars in their printing form (step 54a, `model/self/grammars.tuml`):
//! ISO EBNF (ISO/IEC 14977) read into a model, written back, and made from
//! qed's own grammars. Every grammar reaches the checking form (plain BNF,
//! [`super::bnf`]) through this one model.
//!
//! The EBNF read is the subset `qed grammar` writes: rules `name = … ;`,
//! choices `|`, sequences (by spacing, or `,` as ISO writes them), optional
//! parts `[ … ]`, repetitions `{ … }`, groups `( … )`, words in double or
//! single quotes, and comments `(* … *)`. A name in capitals only (`UPPER`,
//! `NUMBER`) is a class of words the lexer reads; any other name is a rule.
//!
//! A printing grammar (step 54b) adds, in the manner of Xtext, what maps a
//! metamodel to it: `rule returns Class = … ;`, assignments `name=NAME`,
//! `members+=member` (the next item of a list) and `abstract?="abstract"`
//! (written when true), and `#Kind` at the start of an alternative for the
//! kind of an abstract class, or the value of an enumeration, it prints.
//! Its layout marks (step 54d) are ISO's special sequences: `? newline ?`,
//! `? indent ?`, `? dedent ?` and `? glue ?`.

use super::{G, TERMINALS, quote};
use crate::grammars::{
    AssignOperator, Carrier, Comment, GrammarRule, LayoutKind, PrintingGrammar, Term, WordClass,
};

/// qed's own grammar rules (as `grammar::rules` gives them) in the
/// printing form; the first rule is the start.
pub fn from_rules(name: &str, rules: &[(&'static str, G)]) -> PrintingGrammar {
    fn term(g: &G) -> Term {
        match g {
            G::Lit(s) => Term::Literal { text: s.clone() },
            G::Ref(n) if TERMINALS.contains(n) => Term::Lexeme {
                class: (*n).to_string(),
            },
            G::Ref(n) => Term::RuleRef {
                rule: (*n).to_string(),
            },
            G::Seq(items) => sequence(items.iter().map(term).collect()),
            G::Alt(options) => Term::Alternatives {
                options: options.iter().map(term).collect(),
            },
            G::Opt(x) => Term::Optional {
                term: Box::new(term(x)),
            },
            G::Star(x) => Term::Repetition {
                term: Box::new(term(x)),
            },
        }
    }
    PrintingGrammar {
        name: name.to_string(),
        start: rules.first().map(|r| r.0.to_string()).unwrap_or_default(),
        indentation: None,
        width: None,
        uses: Vec::new(),
        parsed: Vec::new(),
        name_ends: Vec::new(),
        classes: Vec::new(),
        comments: Vec::new(),
        identifiers: None,
        carriers: Vec::new(),
        rules: rules
            .iter()
            .map(|(n, g)| GrammarRule {
                name: (*n).to_string(),
                body: term(g),
                returns: None,
            })
            .collect(),
    }
}

/// A sequence as EBNF reads it back: nested sequences flattened, one item
/// alone not wrapped.
fn sequence(items: Vec<Term>) -> Term {
    let mut flat = Vec::new();
    for t in items {
        match t {
            Term::Sequence { items } => flat.extend(items),
            t => flat.push(t),
        }
    }
    if flat.len() == 1 {
        flat.pop().unwrap()
    } else {
        Term::Sequence { items: flat }
    }
}

/// `g` as it prints: without what its compiled reader says it expected
/// (`? expected a class name ?`), before a part or as the last choice.
pub fn as_printed(g: &PrintingGrammar) -> std::borrow::Cow<'_, PrintingGrammar> {
    fn has(t: &Term) -> bool {
        matches!(t, Term::Expectation { .. }) || t.children().into_iter().any(has)
    }
    fn strip(t: &Term) -> Term {
        let kept = |items: &[Term]| -> Vec<Term> {
            items
                .iter()
                .filter(|t| !matches!(t, Term::Expectation { .. }))
                .map(strip)
                .collect()
        };
        match t {
            Term::Sequence { items } => sequence(kept(items)),
            Term::Alternatives { options } => {
                let mut options = kept(options);
                if options.len() == 1 {
                    options.pop().unwrap()
                } else {
                    Term::Alternatives { options }
                }
            }
            Term::Optional { term } => Term::Optional {
                term: Box::new(strip(term)),
            },
            Term::Repetition { term } => Term::Repetition {
                term: Box::new(strip(term)),
            },
            Term::Assignment {
                attribute,
                operator,
                term,
            } => Term::Assignment {
                attribute: attribute.clone(),
                operator: operator.clone(),
                term: Box::new(strip(term)),
            },
            t => t.clone(),
        }
    }
    if !g.rules.iter().any(|r| has(&r.body)) {
        return std::borrow::Cow::Borrowed(g);
    }
    let mut g = g.clone();
    for r in &mut g.rules {
        r.body = strip(&r.body);
    }
    std::borrow::Cow::Owned(g)
}

/// The grammar in EBNF, one rule per line, as `qed grammar` writes it.
pub fn to_ebnf(g: &PrintingGrammar) -> String {
    let rules: String = g
        .rules
        .iter()
        .map(|r| match &r.returns {
            Some(c) => format!("{} returns {c} = {} ;\n", r.name, term_text(&r.body, true)),
            None => format!("{} = {} ;\n", r.name, term_text(&r.body, true)),
        })
        .collect();
    let mut head = String::new();
    if let Some(n) = g.indentation {
        head.push_str(&format!("? indentation {n} ?\n"));
    }
    if let Some(n) = g.width {
        head.push_str(&format!("? width {n} ?\n"));
    }
    if !g.uses.is_empty() {
        head.push_str(&format!("? uses {} ?\n", g.uses.join(", ")));
    }
    if !g.parsed.is_empty() {
        head.push_str(&format!("? parsed {} ?\n", g.parsed.join(", ")));
    }
    if !g.name_ends.is_empty() {
        head.push_str(&format!(
            "? names end before {} ?\n",
            g.name_ends.join(", ")
        ));
    }
    for c in &g.comments {
        head.push_str(&match &c.end {
            Some(end) => format!("? comment from {} to {} ?\n", quote(&c.start), quote(end)),
            None => format!("? comment from {} ?\n", quote(&c.start)),
        });
    }
    for c in &g.classes {
        head.push_str(&format!("? class {} written as {} ?\n", c.name, c.pattern));
    }
    if let Some(c) = &g.identifiers {
        head.push_str(&format!("? identifiers {c} ?\n"));
    }
    if !g.carriers.is_empty() {
        let all: Vec<String> = g
            .carriers
            .iter()
            .map(|c| format!("{}.{}", c.class, c.attribute))
            .collect();
        head.push_str(&format!("? changes follow {} ?\n", all.join(", ")));
    }
    head + &rules
}

/// A term in EBNF; a choice inside another term is put in parentheses.
fn term_text(t: &Term, top: bool) -> String {
    match t {
        Term::Literal { text } => quote(text),
        Term::Lexeme { class } => class.clone(),
        Term::RuleRef { rule } => rule.clone(),
        Term::Sequence { items } => items
            .iter()
            .map(|x| term_text(x, false))
            .collect::<Vec<_>>()
            .join(" "),
        Term::Alternatives { options } => {
            let s = options
                .iter()
                .map(|x| term_text(x, false))
                .collect::<Vec<_>>()
                .join(" | ");
            if top { s } else { format!("( {s} )") }
        }
        Term::Optional { term } => format!("[ {} ]", term_text(term, true)),
        Term::Repetition { term } => format!("{{ {} }}", term_text(term, true)),
        Term::Assignment {
            attribute,
            operator,
            term,
        } => {
            let op = match operator {
                AssignOperator::SetValue => "=",
                AssignOperator::AddItem => "+=",
                AssignOperator::SetFlag => "?=",
            };
            // A choice assigned is put in parentheses, as any term inside another.
            format!("{attribute}{op}{}", term_text(term, false))
        }
        Term::Case { kind } => format!("#{kind}"),
        Term::Expectation { what } => format!("? expected {what} ?"),
        Term::Layout { kind, width } => {
            let word = match kind {
                LayoutKind::Newline => "newline",
                LayoutKind::Indent => "indent",
                LayoutKind::Dedent => "dedent",
                LayoutKind::Glue => "glue",
                LayoutKind::Flush => "flush",
                LayoutKind::Align => "align",
                LayoutKind::Group => "group",
                LayoutKind::End => "end",
                LayoutKind::Line => "line",
                LayoutKind::Fits => "fits",
            };
            match width {
                Some(n) => format!("? {word} {n} ?"),
                None => format!("? {word} ?"),
            }
        }
    }
}

/// Reads a grammar written in EBNF; the first rule is the start. Refuses a
/// rule defined twice, with its line.
pub fn parse_ebnf(name: &str, text: &str) -> Result<PrintingGrammar, String> {
    let tokens = lex(text)?;
    let mut p = Parser {
        tokens,
        at: 0,
        inside: 0,
    };
    let mut rules: Vec<GrammarRule> = Vec::new();
    // `? indentation 4 ?` before the first rule: the step of `? indent ?`;
    // `? width 100 ?`: the longest line.
    let mut indentation = None;
    let mut width = None;
    // `? uses value, factor ?`: a module's joins (step 56); `? parsed
    // term ?`: the rules a compiled reader leaves to the language's own
    // parser (step 56b).
    let mut uses = Vec::new();
    let mut parsed = Vec::new();
    // `? names end before "followed" "by", "that" ?`: the phrases before
    // which every name of the language ends (step 56b).
    let mut name_ends = Vec::new();
    // What a text of the format is made of, for `qed read` (step 50).
    let (mut classes, mut comments) = (Vec::<WordClass>::new(), Vec::new());
    let (mut identifiers, mut carriers) = (None, Vec::new());
    while let Some(Tok::Special(text)) = p.peek().cloned() {
        let line = p.line();
        let number = |word: &str, low: i64, high: i64| {
            text.strip_prefix(word)
                .and_then(|n| n.trim().parse::<i64>().ok())
                .filter(|n| (low..=high).contains(n))
        };
        if let Some(n) = number("indentation ", 1, 8) {
            indentation = Some(n);
        } else if let Some(n) = number("width ", 20, 200) {
            width = Some(n);
        } else if let Some(names) = text.strip_prefix("uses ") {
            uses.extend(rule_names(names));
        } else if let Some(names) = text.strip_prefix("parsed ") {
            parsed.extend(rule_names(names));
        } else if let Some(ends) = text.strip_prefix("names end before ") {
            name_ends.extend(
                ends.split(',')
                    .map(|e| e.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|e| !e.is_empty()),
            );
        } else if let Some(said) = text.strip_prefix("class ") {
            let (name, pattern) = said
                .split_once(" written as ")
                .map(|(n, p)| (n.trim(), p.trim()))
                .filter(|(n, _)| is_class(n))
                .ok_or_else(|| {
                    format!(
                        "line {line}: write ? class NAME written as PATTERN ?, the name in capitals"
                    )
                })?;
            if classes.iter().any(|c| c.name == name) {
                return Err(format!("line {line}: the class {name} is defined twice"));
            }
            super::words::pattern(pattern).map_err(|e| format!("line {line}: {e}"))?;
            classes.push(WordClass {
                name: name.to_string(),
                pattern: pattern.to_string(),
            });
        } else if let Some(said) = text.strip_prefix("comment from ") {
            comments.push(comment(said).ok_or_else(|| {
                format!("line {line}: write ? comment from \"START\" to \"END\" ? or ? comment from \"START\" ?")
            })?);
        } else if let Some(name) = text.strip_prefix("identifiers ") {
            identifiers = Some(name.trim().to_string());
        } else if let Some(all) = text.strip_prefix("changes follow ") {
            for c in all.split(',').map(str::trim) {
                let (class, attribute) = c.split_once('.').ok_or_else(|| {
                    format!("line {line}: write ? changes follow CLASS.ATTRIBUTE, … ?")
                })?;
                carriers.push(Carrier {
                    class: class.trim().to_string(),
                    attribute: attribute.trim().to_string(),
                });
            }
        } else {
            return Err(format!(
                "line {line}: before the first rule, write ? indentation N ? with N from 1 to 8, ? width N ? with N from 20 to 200, ? uses RULE, RULE ?, ? parsed RULE, RULE ?, ? names end before PHRASE, PHRASE ?, ? class NAME written as PATTERN ?, ? comment from \"START\" to \"END\" ?, ? identifiers CLASS ? or ? changes follow CLASS.ATTRIBUTE ?"
            ));
        }
        p.at += 1;
    }
    while p.peek().is_some() {
        let line = p.line();
        let rule = match p.next() {
            Some(Tok::Name(n)) => n,
            other => return Err(p.error(line, "a rule name", other)),
        };
        let returns = if p.peek() == Some(&Tok::Name("returns".into())) {
            p.at += 1;
            match p.next() {
                Some(Tok::Name(c)) => Some(c),
                other => return Err(p.error(line, "a class after \"returns\"", other)),
            }
        } else {
            None
        };
        p.expect(Tok::Sym('='), line)?;
        let body = p.choice()?;
        p.expect(Tok::Sym(';'), line)?;
        if rules.iter().any(|r| r.name == rule) {
            return Err(format!("line {line}: the rule {rule} is defined twice"));
        }
        rules.push(GrammarRule {
            name: rule,
            body,
            returns,
        });
    }
    let start = rules
        .first()
        .map(|r| r.name.clone())
        .ok_or("the grammar has no rule")?;
    Ok(PrintingGrammar {
        name: name.to_string(),
        start,
        rules,
        indentation,
        width,
        uses,
        parsed,
        name_ends,
        classes,
        comments,
        identifiers,
        carriers,
    })
}

/// Whether `name` names a class of words: capitals, digits and `_`.
fn is_class(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// `"/*" to "*/"`, or `"//"`.
fn comment(said: &str) -> Option<Comment> {
    let Ok(words) = lex(said) else { return None };
    let words: Vec<Tok> = words.into_iter().map(|t| t.0).collect();
    match words.as_slice() {
        [Tok::Word(start)] if !start.is_empty() => Some(Comment {
            start: start.clone(),
            end: None,
        }),
        [Tok::Word(start), Tok::Name(to), Tok::Word(end)]
            if to == "to" && !start.is_empty() && !end.is_empty() =>
        {
            Some(Comment {
                start: start.clone(),
                end: Some(end.clone()),
            })
        }
        _ => None,
    }
}

/// The rule names of a header mark: `value, factor`.
fn rule_names(names: &str) -> impl Iterator<Item = String> + '_ {
    names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Word(String),
    Sym(char),
    /// `=`, `+=` or `?=` right after a name: an assignment.
    Assign(String, AssignOperator),
    /// `#Kind`.
    Case(String),
    /// `? newline ?`: a special sequence, the text between the marks.
    Special(String),
}

fn lex(text: &str) -> Result<Vec<(Tok, usize)>, String> {
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut line) = (0, 1);
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '(' && chars.get(i + 1) == Some(&'*') {
            let from = line;
            i += 2;
            loop {
                match (chars.get(i), chars.get(i + 1)) {
                    (Some('*'), Some(')')) => break,
                    (Some('\n'), _) => line += 1,
                    (None, _) => return Err(format!("line {from}: a comment is not closed")),
                    _ => {}
                }
                i += 1;
            }
            i += 2;
        } else if c == '"' || c == '\'' {
            let mut word = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    Some('\\') if c == '"' => {
                        word.extend(chars.get(i + 1));
                        i += 2;
                    }
                    Some(&q) if q == c => break,
                    Some('\n') | None => return Err(format!("line {line}: a word is not closed")),
                    Some(&ch) => {
                        word.push(ch);
                        i += 1;
                    }
                }
            }
            i += 1;
            out.push((Tok::Word(word), line));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let from = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let name: String = chars[from..i].iter().collect();
            // `name=`, `name+=`, `name?=` (no space): an assignment; a rule's
            // `name = …` is written with spaces.
            let op = match (chars.get(i), chars.get(i + 1)) {
                (Some('='), Some(c)) if !c.is_whitespace() => Some((1, AssignOperator::SetValue)),
                (Some('+'), Some('=')) => Some((2, AssignOperator::AddItem)),
                (Some('?'), Some('=')) => Some((2, AssignOperator::SetFlag)),
                _ => None,
            };
            match op {
                Some((n, op)) => {
                    i += n;
                    out.push((Tok::Assign(name, op), line));
                }
                None => out.push((Tok::Name(name), line)),
            }
        } else if c == '?' {
            // An ISO EBNF special sequence, `? newline ?`: a layout mark.
            let from = i + 1;
            i += 1;
            // A `?` in double quotes is a part of the pattern of a class.
            let mut quoted = false;
            while chars
                .get(i)
                .is_some_and(|&ch| (quoted || ch != '?') && ch != '\n')
            {
                quoted ^= chars[i] == '"' && chars[i - 1] != '\\';
                i += 1;
            }
            if chars.get(i) != Some(&'?') {
                return Err(format!("line {line}: a special sequence is not closed"));
            }
            let text: String = chars[from..i].iter().collect();
            i += 1;
            out.push((Tok::Special(text.trim().to_string()), line));
        } else if c == '#' {
            let from = i + 1;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push((Tok::Case(chars[from..i].iter().collect()), line));
        } else if "=|;[]{}(),".contains(c) {
            out.push((Tok::Sym(c), line));
            i += 1;
        } else {
            return Err(format!("line {line}: unexpected {c:?}"));
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<(Tok, usize)>,
    at: usize,
    /// How many brackets are open.
    inside: usize,
}

/// How deep the brackets of a rule may nest: a grammar may come from
/// outside, and every use of it recurses with them.
const NESTING: usize = 64;

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at).map(|t| &t.0)
    }
    fn line(&self) -> usize {
        self.tokens
            .get(self.at)
            .or(self.tokens.last())
            .map_or(1, |t| t.1)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.tokens.get(self.at).map(|t| t.0.clone());
        self.at += 1;
        t
    }
    fn error(&self, line: usize, expected: &str, found: Option<Tok>) -> String {
        let found = match found {
            Some(Tok::Name(n)) => n,
            Some(Tok::Word(w)) => quote(&w),
            Some(Tok::Sym(c)) => c.to_string(),
            Some(Tok::Assign(n, _)) => format!("{n}="),
            Some(Tok::Case(k)) => format!("#{k}"),
            Some(Tok::Special(t)) => format!("? {t} ?"),
            None => "the end".into(),
        };
        format!("line {line}: expected {expected}, found {found}")
    }
    fn expect(&mut self, t: Tok, rule_line: usize) -> Result<(), String> {
        let line = self.line().max(rule_line);
        match self.next() {
            Some(found) if found == t => Ok(()),
            other => {
                let Tok::Sym(c) = t else { unreachable!() };
                Err(self.error(line, &format!("\"{c}\""), other))
            }
        }
    }
    fn choice(&mut self) -> Result<Term, String> {
        self.inside += 1;
        if self.inside > NESTING {
            return Err(format!(
                "line {}: brackets nest more than {NESTING} deep",
                self.line()
            ));
        }
        let made = self.options();
        self.inside -= 1;
        made
    }
    fn options(&mut self) -> Result<Term, String> {
        let mut options = vec![self.sequence()?];
        while self.peek() == Some(&Tok::Sym('|')) {
            self.at += 1;
            options.push(self.sequence()?);
        }
        Ok(if options.len() == 1 {
            options.pop().unwrap()
        } else {
            Term::Alternatives { options }
        })
    }
    fn sequence(&mut self) -> Result<Term, String> {
        let mut items = Vec::new();
        loop {
            match self.peek() {
                Some(Tok::Sym(',')) if !items.is_empty() => self.at += 1,
                Some(
                    Tok::Name(_)
                    | Tok::Word(_)
                    | Tok::Assign(..)
                    | Tok::Case(_)
                    | Tok::Special(_)
                    | Tok::Sym('[' | '{' | '('),
                ) => {}
                _ => break,
            }
            items.push(self.factor()?);
        }
        if items.is_empty() {
            let line = self.line();
            let found = self.peek().cloned();
            return Err(self.error(line, "a word, a name, \"[\", \"{\" or \"(\"", found));
        }
        Ok(sequence(items))
    }
    fn factor(&mut self) -> Result<Term, String> {
        let line = self.line();
        Ok(match self.next() {
            Some(Tok::Word(text)) => Term::Literal { text },
            Some(Tok::Name(n)) if is_class(&n) => Term::Lexeme { class: n },
            Some(Tok::Name(rule)) => Term::RuleRef { rule },
            Some(Tok::Case(kind)) => Term::Case { kind },
            // `? expected a class name ?`: what a compiled reader says.
            Some(Tok::Special(text)) if text.starts_with("expected ") => Term::Expectation {
                what: text["expected ".len()..].trim().to_string(),
            },
            Some(Tok::Special(text)) => {
                let (word, width) = match text.split_once(' ') {
                    Some(("group", n)) => (
                        "group",
                        Some(
                            n.trim()
                                .parse::<i64>()
                                .ok()
                                .filter(|n| (1..=200).contains(n))
                                .ok_or(format!(
                                    "line {line}: write ? group N ? with N from 1 to 200"
                                ))?,
                        ),
                    ),
                    _ => (text.as_str(), None),
                };
                Term::Layout {
                    kind: match word {
                        "newline" => LayoutKind::Newline,
                        "indent" => LayoutKind::Indent,
                        "dedent" => LayoutKind::Dedent,
                        "glue" => LayoutKind::Glue,
                        "flush" => LayoutKind::Flush,
                        "align" => LayoutKind::Align,
                        "group" => LayoutKind::Group,
                        "end" => LayoutKind::End,
                        "line" => LayoutKind::Line,
                        "fits" => LayoutKind::Fits,
                        _ => {
                            return Err(format!(
                                "line {line}: ? {text} ? is no layout mark: write ? newline ?, ? indent ?, ? dedent ?, ? glue ?, ? flush ?, ? align ?, ? group ? (or ? group N ?), ? end ?, ? line ?, ? fits ? or ? expected WHAT ?"
                            ));
                        }
                    },
                    width,
                }
            }
            Some(Tok::Assign(attribute, operator)) => Term::Assignment {
                attribute,
                operator,
                term: Box::new(self.factor()?),
            },
            Some(Tok::Sym('[')) => {
                let t = self.choice()?;
                self.expect(Tok::Sym(']'), line)?;
                Term::Optional { term: Box::new(t) }
            }
            Some(Tok::Sym('{')) => {
                let t = self.choice()?;
                self.expect(Tok::Sym('}'), line)?;
                Term::Repetition { term: Box::new(t) }
            }
            Some(Tok::Sym('(')) => {
                let t = self.choice()?;
                self.expect(Tok::Sym(')'), line)?;
                t
            }
            other => return Err(self.error(line, "a word, a name, \"[\", \"{\" or \"(\"", other)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::{Start, ebnf, rules};

    /// qed's own grammars: the printing form writes the EBNF `qed grammar`
    /// always wrote, and reads it back to the same model.
    #[test]
    fn qeds_grammars_round_trip_through_ebnf() {
        for start in [
            Start::Model,
            Start::Patch,
            Start::Target,
            Start::Transformation,
        ] {
            let rules = rules(start, None);
            let g = from_rules("g", &rules);
            let text = to_ebnf(&g);
            let exported = ebnf(&rules);
            assert!(exported.ends_with(&text), "{start:?}");
            assert_eq!(parse_ebnf("g", &exported).unwrap(), g, "{start:?}");
        }
    }

    #[test]
    fn reads_iso_ebnf() {
        let g = parse_ebnf(
            "t",
            "(* a test *)\nlist = item, { ',', item } ;\nitem = 'not' | NAME | ( \"a\" [ \"b\" ] ) ;\n",
        )
        .unwrap();
        assert_eq!(g.start, "list");
        assert_eq!(
            to_ebnf(&g),
            "list = item { \",\" item } ;\nitem = \"not\" | NAME | \"a\" [ \"b\" ] ;\n"
        );
        assert!(
            parse_ebnf("t", "a = \"x\" ;\na = \"y\" ;")
                .unwrap_err()
                .contains("defined twice")
        );
        assert!(parse_ebnf("t", "a = ;").unwrap_err().contains("line 1"));
    }

    #[test]
    fn layout_marks_are_special_sequences() {
        let g = parse_ebnf(
            "t",
            "a = \"(\" ? glue ? b ? newline ? ? indent ? ;\nb = \"x\" ;",
        )
        .unwrap();
        let Term::Sequence { items } = &g.rules[0].body else {
            panic!("{:?}", g.rules[0].body)
        };
        assert_eq!(
            items[1],
            Term::Layout {
                kind: LayoutKind::Glue,
                width: None
            }
        );
        let text = to_ebnf(&g);
        assert!(
            text.contains("\"(\" ? glue ? b ? newline ? ? indent ?"),
            "{text}"
        );
        assert_eq!(parse_ebnf("t", &text).unwrap(), g);
        assert!(
            parse_ebnf("t", "a = ? space ? ;")
                .unwrap_err()
                .contains("no layout mark")
        );
        // The step of `? indent ?`, before the first rule.
        let g = parse_ebnf("t", "? indentation 4 ?\na = \"x\" ;").unwrap();
        assert_eq!(g.indentation, Some(4));
        assert_eq!(parse_ebnf("t", &to_ebnf(&g)).unwrap(), g);
        assert!(parse_ebnf("t", "? indentation 9 ?\na = \"x\" ;").is_err());
    }

    #[test]
    fn expectations_are_read_and_not_printed() {
        let text = "a = \"x\" ? expected a name ? n=WORD ( \".\" | ? expected the end ? ) ;\n";
        let g = parse_ebnf("t", text).unwrap();
        assert_eq!(to_ebnf(&g), text);
        assert_eq!(to_ebnf(&as_printed(&g)), "a = \"x\" n=WORD \".\" ;\n");
        assert_eq!(
            crate::grammar::unparse::print(&g, "a", &serde_json::json!({ "n": "y" })).unwrap(),
            "x y.\n"
        );
        assert_eq!(super::super::bnf::bnf(&g).productions.len(), 1);
    }

    #[test]
    fn groups_and_alternatives_measure() {
        // As rustfmt writes a call: the arguments on one line when they fit
        // 20 columns and the line 40, else one per line.
        let g = parse_ebnf(
            "t",
            "? indentation 4 ?\n? width 40 ?\n\
             call = \"let\" name=WORD \"=\" f=WORD ? glue ? \"(\" ? glue ? args ? glue ? \")\" ? glue ? \";\" ;\n\
             args = ? fits ? ? group 20 ? [ a+=WORD { ? glue ? \",\" a+=WORD } ] ? end ?\n\
             | ? indent ? ? newline ? { a+=WORD ? glue ? \",\" ? newline ? } ? dedent ? ;",
        )
        .unwrap();
        assert_eq!(parse_ebnf("t", &to_ebnf(&g)).unwrap(), g);
        let call = |name: &str, args: &[&str]| {
            crate::grammar::unparse::print(
                &g,
                "call",
                &serde_json::json!({ "name": name, "f": "f", "a": args }),
            )
            .unwrap()
        };
        assert_eq!(call("x", &["a", "b"]), "let x = f(a, b);");
        // Wider than the group's 20 columns.
        assert_eq!(
            call("x", &["alpha", "beta", "gamma", "delta"]),
            "let x = f(\n    alpha,\n    beta,\n    gamma,\n    delta,\n);"
        );
        // Within 20 columns, but the line would pass 40.
        assert_eq!(
            call("a_rather_long_name_here", &["alpha", "beta"]),
            "let a_rather_long_name_here = f(\n    alpha,\n    beta,\n);"
        );
        // A group with line marks: on one line, or broken at them.
        let g = parse_ebnf(
            "t",
            "? width 20 ?\na = ? group ? x=WORD ? line ? \"&&\" y=WORD ? end ? ? glue ? \";\" ;",
        )
        .unwrap();
        let both = |x: &str, y: &str| {
            crate::grammar::unparse::print(&g, "a", &serde_json::json!({ "x": x, "y": y })).unwrap()
        };
        assert_eq!(both("p", "q"), "p && q;");
        assert_eq!(
            both("a_long_condition", "another"),
            "a_long_condition\n&& another;"
        );
        assert!(parse_ebnf("t", "a = ? group 0 ? \"x\" ? end ? ;").is_err());
    }

    #[test]
    fn notes_line_up_in_lines_that_follow_one_another() {
        let g = parse_ebnf(
            "t",
            "a = { fields+=f } ; f = name=WORD ? glue ? \"=\" ? glue ? size=RUST_INT ? glue ? \",\" [ ? align ? \"//\" note=WORD ] ? newline ? ;",
        )
        .unwrap();
        assert!(to_ebnf(&g).contains("? align ? \"//\""));
        let x = serde_json::json!({ "fields": [
            { "name": "a", "size": 1, "note": "one" },
            { "name": "longer", "size": -240_000, "note": "two" },
            { "name": "alone", "size": 99_999 },
            { "name": "b", "size": 1_000_000, "note": "three" },
        ] });
        assert_eq!(
            crate::grammar::unparse::print(&g, "a", &x).unwrap(),
            "a=1,             // one\nlonger=-240_000, // two\nalone=99999,\nb=1_000_000, // three\n"
        );
    }

    #[test]
    fn flush_starts_one_line_at_the_left_margin() {
        let g = parse_ebnf(
            "t",
            "? indentation 4 ?\na = \"begin\" ? newline ? ? indent ? x=WORD ? newline ? ? flush ? \"`ifdef\" ? newline ? y=WORD ? newline ? ? dedent ? \"end\" ;",
        )
        .unwrap();
        assert!(to_ebnf(&g).contains("? flush ? \"`ifdef\""));
        let text =
            crate::grammar::unparse::print(&g, "a", &serde_json::json!({ "x": "p;", "y": "q;" }))
                .unwrap();
        assert_eq!(text, "begin\n    p;\n`ifdef\n    q;\nend");
    }
}
