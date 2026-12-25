//! Printing grammars read in reverse (step 56b): how a parser decides,
//! from the next words, what a printing grammar wrote. The self cartridge
//! compiles a readable printing grammar into a parser
//! (`generated/self/rust/patch_parser.rs`) with these decisions, and
//! `qed grammar FILE --check --metamodel MODEL` checks them.
//!
//! Read, a printing grammar means:
//! - a word or punctuation is read as it is; a layout mark is spacing;
//! - a class of words is a part of the model language that the model's
//!   own parser reads (`TUML_DECLARATION`, `TUML_MODEL`): its value is the
//!   text as written ([`crate::tuml::syntax::reading::CLASSES`]);
//! - `x=ABSENT` and `x+=END` read nothing;
//! - alternatives that begin with the same terms read them once, then
//!   are decided by the next words: at most [`LOOKAHEAD`] of them, tried in
//!   the grammar's order. When none is there, the last alternative that
//!   begins with a class of words, or that may be empty, is read (and its
//!   class says what it expected); with none, the choice says which words
//!   it expected;
//! - an optional part is read, and a repetition repeated, when the next
//!   word begins it; a repetition at the end of the first rule repeats
//!   until the end of the text.
//!
//! No backtracking: a decision, once made, is final.

use std::collections::BTreeMap;

use crate::grammars::{AssignOperator, LayoutKind, PrintingGrammar, Term};

/// The most words a choice may look ahead.
pub const LOOKAHEAD: usize = 2;

/// The token of a punctuation mark, as the lexer names it (`":"` is
/// `Colon`): read and tested as a token, not as a word.
pub fn symbol(word: &str) -> Option<&'static str> {
    Some(match word {
        ":" => "Colon",
        "," => "Comma",
        "." => "Period",
        "(" => "LParen",
        ")" => "RParen",
        "-" => "Dash",
        _ => return None,
    })
}

/// What a decision looks at: a word of the grammar or a class of words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Atom {
    Word(String),
    Class(String),
}

/// How a choice is decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Read this alternative.
    Take(usize),
    /// Test the word at `offset` (0 the next one) against each atom in
    /// order; when none is there, read `default`, or say `expected`.
    Test {
        offset: usize,
        tests: Vec<(Vec<Atom>, Decision)>,
        default: Option<usize>,
        expected: String,
    },
}

/// A choice read: the terms its alternatives begin with, read once, what
/// is left of each alternative, and how to decide between them.
pub struct Choice<'t> {
    pub prefix: Vec<&'t Term>,
    pub rests: Vec<Vec<&'t Term>>,
    pub decision: Decision,
}

/// The rules of a grammar, for reading.
pub struct Reading<'g> {
    rules: BTreeMap<&'g str, &'g Term>,
}

/// The items of a sequence, or the term alone.
pub fn items(t: &Term) -> Vec<&Term> {
    match t {
        Term::Sequence { items } => items.iter().collect(),
        t => vec![t],
    }
}

/// Terms that read nothing.
fn silent(t: &Term) -> bool {
    match t {
        Term::Layout { .. } | Term::Case { .. } => true,
        Term::Lexeme { class } => class == "END" || class == "ABSENT",
        Term::Assignment { term, .. } => silent(term),
        _ => false,
    }
}

impl<'g> Reading<'g> {
    pub fn new(g: &'g PrintingGrammar) -> Self {
        Reading {
            rules: g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect(),
        }
    }

    /// The words (at most `k`) that `items` can begin with, each list in
    /// the order the grammar gives them; a list shorter than `k` ends with
    /// the items, and what follows them decides.
    pub fn sequences<'a>(&'a self, items: &[&'a Term], k: usize) -> Result<Vec<Vec<Atom>>, String> {
        let mut out = Vec::new();
        self.walk(items.to_vec(), k, Vec::new(), &mut out, 0)?;
        Ok(out)
    }

    fn walk<'a>(
        &'a self,
        items: Vec<&'a Term>,
        k: usize,
        prefix: Vec<Atom>,
        out: &mut Vec<Vec<Atom>>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 64 {
            return Err("a rule refers to itself before reading a word".into());
        }
        let Some((first, rest)) = items.split_first() else {
            if !out.contains(&prefix) {
                out.push(prefix);
            }
            return Ok(());
        };
        if prefix.len() == k {
            if !out.contains(&prefix) {
                out.push(prefix);
            }
            return Ok(());
        }
        let then = |x: Vec<&'a Term>| -> Vec<&'a Term> {
            x.into_iter().chain(rest.iter().copied()).collect()
        };
        let atom = |a: Atom| {
            let mut p = prefix.clone();
            p.push(a);
            p
        };
        match first {
            t if silent(t) => self.walk(rest.to_vec(), k, prefix, out, depth),
            Term::Literal { text } => {
                self.walk(rest.to_vec(), k, atom(Atom::Word(text.clone())), out, depth)
            }
            Term::Lexeme { class } => self.walk(
                rest.to_vec(),
                k,
                atom(Atom::Class(class.clone())),
                out,
                depth,
            ),
            Term::Assignment { term, .. } => self.walk(then(vec![&**term]), k, prefix, out, depth),
            Term::Sequence { items } => {
                self.walk(then(items.iter().collect()), k, prefix, out, depth)
            }
            Term::Alternatives { options } => {
                for o in options {
                    self.walk(then(vec![o]), k, prefix.clone(), out, depth + 1)?;
                }
                Ok(())
            }
            Term::Optional { term } => {
                self.walk(rest.to_vec(), k, prefix.clone(), out, depth)?;
                self.walk(then(vec![&**term]), k, prefix, out, depth + 1)
            }
            Term::Repetition { term } => {
                self.walk(rest.to_vec(), k, prefix.clone(), out, depth)?;
                self.walk(then(vec![&**term, first]), k, prefix, out, depth + 1)
            }
            Term::RuleRef { rule } => {
                let body = self
                    .rules
                    .get(rule.as_str())
                    .ok_or_else(|| format!("no rule {rule}"))?;
                self.walk(then(vec![*body]), k, prefix, out, depth + 1)
            }
            Term::Layout { .. } | Term::Case { .. } => unreachable!("silent"),
        }
    }

    /// The words that begin an optional part or a turn of a repetition,
    /// which must read at least one.
    pub fn starts(&self, t: &Term) -> Result<Vec<Atom>, String> {
        let mut atoms = Vec::new();
        for s in self.sequences(&[t], 1)? {
            match s.into_iter().next() {
                Some(a) if !atoms.contains(&a) => atoms.push(a),
                Some(_) => {}
                None => return Err("an optional part or a repetition may read nothing".into()),
            }
        }
        Ok(atoms)
    }

    /// How the alternatives `options` are read.
    pub fn choice<'t>(&self, options: &'t [Term]) -> Result<Choice<'t>, String> {
        let all: Vec<Vec<&Term>> = options.iter().map(items).collect();
        let mut n = 0;
        while all.iter().all(|o| {
            o.get(n)
                .is_some_and(|t| !matches!(t, Term::Case { .. }) && *t == all[0][n])
        }) {
            n += 1;
        }
        let prefix = all[0][..n].to_vec();
        let rests: Vec<Vec<&Term>> = all.iter().map(|o| o[n..].to_vec()).collect();
        let mut seqs = Vec::new();
        for (i, r) in rests.iter().enumerate() {
            seqs.push((i, self.sequences(r, LOOKAHEAD)?));
        }
        let decision = decide(&seqs, 0, &rests)?;
        Ok(Choice {
            prefix,
            rests,
            decision,
        })
    }
}

/// The decision between `options` (each with the words it can begin
/// with), from the word at `offset`.
fn decide(
    options: &[(usize, Vec<Vec<Atom>>)],
    offset: usize,
    rests: &[Vec<&Term>],
) -> Result<Decision, String> {
    if let [(only, _)] = options {
        return Ok(Decision::Take(*only));
    }
    // Alternatives that may end here, or that begin with a class here.
    let open: Vec<usize> = options
        .iter()
        .filter(|(_, s)| s.iter().any(|s| s.len() <= offset))
        .map(|o| o.0)
        .collect();
    if open.len() > 1 {
        return Err(format!(
            "alternatives {} may all read nothing here",
            list(&open)
        ));
    }
    let default = open.first().copied().or_else(|| {
        options
            .iter()
            .rev()
            .find(|(_, s)| {
                s.iter()
                    .any(|s| matches!(s.get(offset), Some(Atom::Class(_))))
            })
            .map(|o| o.0)
    });
    // Each word in the order the alternatives give it, with the
    // alternatives it begins.
    let mut words: Vec<(Atom, Vec<usize>)> = Vec::new();
    for (i, seqs) in options {
        for s in seqs {
            let Some(a) = s.get(offset) else { continue };
            match words.iter_mut().find(|w| w.0 == *a) {
                Some(w) if !w.1.contains(i) => w.1.push(*i),
                Some(_) => {}
                None => words.push((a.clone(), vec![*i])),
            }
        }
    }
    let mut tests: Vec<(Vec<Atom>, Decision)> = Vec::new();
    for (a, which) in words {
        // The default's own class is not tested.
        if matches!(a, Atom::Class(_)) && which.len() == 1 && Some(which[0]) == default {
            continue;
        }
        if matches!(a, Atom::Class(_)) && (offset > 0 || which.len() > 1) {
            return Err(format!(
                "alternatives {} begin with the class {a:?}, which cannot be told apart",
                list(&which)
            ));
        }
        let d = if let [one] = which.as_slice() {
            Decision::Take(*one)
        } else if offset + 1 < LOOKAHEAD {
            let narrowed: Vec<(usize, Vec<Vec<Atom>>)> = options
                .iter()
                .filter(|(i, _)| which.contains(i))
                .map(|(i, s)| {
                    (
                        *i,
                        s.iter()
                            .filter(|s| s.get(offset) == Some(&a))
                            .cloned()
                            .collect(),
                    )
                })
                .collect();
            decide(&narrowed, offset + 1, rests)?
        } else {
            return Err(format!(
                "alternatives {} begin with the same {LOOKAHEAD} words",
                list(&which)
            ));
        };
        // Words that lead to the same alternative are tested together.
        match tests.last_mut() {
            Some((atoms, last)) if *last == d && matches!(d, Decision::Take(_)) => atoms.push(a),
            _ => tests.push((vec![a], d)),
        }
    }
    let shown: Vec<usize> = options.iter().map(|o| o.0).collect();
    Ok(Decision::Test {
        offset,
        tests,
        default,
        expected: expected(&shown, rests),
    })
}

fn list(options: &[usize]) -> String {
    options
        .iter()
        .map(|i| (i + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a choice says it expected: the words each alternative begins
/// with, those glued to the first written together (`"Add:"`), each once.
fn expected(options: &[usize], rests: &[Vec<&Term>]) -> String {
    let mut words: Vec<String> = Vec::new();
    for i in options {
        let mut it = rests[*i]
            .iter()
            .filter(|t| !matches!(t, Term::Case { .. }))
            .skip_while(|t| matches!(t, Term::Layout { .. }))
            .peekable();
        let Some(Term::Literal { text }) = it.next() else {
            continue;
        };
        let mut w = text.clone();
        while let Some(Term::Layout {
            kind: LayoutKind::Glue,
            ..
        }) = it.peek()
        {
            it.next();
            match it.next() {
                Some(Term::Literal { text }) => w.push_str(text),
                _ => break,
            }
        }
        let w = format!("\"{w}\"");
        if !words.contains(&w) {
            words.push(w);
        }
    }
    match words.split_last() {
        None => "a word".into(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

/// What reading `g` would refuse: a class no reader knows, a choice the
/// next [`LOOKAHEAD`] words do not decide, an optional part or repetition
/// that may read nothing.
pub fn check(g: &PrintingGrammar) -> Vec<String> {
    let reading = Reading::new(g);
    let mut out = Vec::new();
    for r in &g.rules {
        walk_check(&reading, &r.name, &r.body, &mut out);
    }
    out
}

fn walk_check(reading: &Reading, rule: &str, t: &Term, out: &mut Vec<String>) {
    match t {
        Term::Lexeme { class } => {
            if class != "END"
                && class != "ABSENT"
                && !crate::tuml::syntax::reading::CLASSES.contains(&class.as_str())
            {
                out.push(format!("{rule}: no reader for the class {class}"));
            }
        }
        Term::Assignment { term, operator, .. } => {
            if *operator == AssignOperator::SetFlag {
                out.push(format!("{rule}: a flag (?=) is not read yet"));
            }
            walk_check(reading, rule, term, out);
        }
        Term::Sequence { items } => {
            for i in items {
                walk_check(reading, rule, i, out);
            }
        }
        Term::Alternatives { options } => {
            if let Err(e) = reading.choice(options) {
                out.push(format!("{rule}: {e}"));
            }
            for o in options {
                walk_check(reading, rule, o, out);
            }
        }
        Term::Optional { term } | Term::Repetition { term } => {
            if let Err(e) = reading.starts(term) {
                out.push(format!("{rule}: {e}"));
            }
            walk_check(reading, rule, term, out);
        }
        Term::Literal { .. } | Term::RuleRef { .. } | Term::Layout { .. } | Term::Case { .. } => {}
    }
}

/// Whether `g` is meant to be read: it uses a class of words a reader
/// knows (`TUML_MODEL`).
pub fn is_read(g: &PrintingGrammar) -> bool {
    fn uses(t: &Term) -> bool {
        match t {
            Term::Lexeme { class } => crate::tuml::syntax::reading::CLASSES
                .iter()
                .any(|c| *c == class && *c != "TUML_DESCRIPTION"),
            Term::Assignment { term, .. } | Term::Optional { term } | Term::Repetition { term } => {
                uses(term)
            }
            Term::Sequence { items } => items.iter().any(uses),
            Term::Alternatives { options } => options.iter().any(uses),
            _ => false,
        }
    }
    g.rules.iter().any(|r| uses(&r.body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::printing::parse_ebnf;

    fn patch() -> PrintingGrammar {
        parse_ebnf(
            "patch.print",
            include_str!("../../../../model/grammar/patch.print.ebnf"),
        )
        .unwrap()
    }

    #[test]
    fn the_patch_grammar_is_read_with_two_words_at_most() {
        let g = patch();
        assert!(is_read(&g));
        assert_eq!(check(&g), Vec::<String>::new());
    }

    #[test]
    fn a_choice_says_what_it_expected() {
        let g = patch();
        let r = Reading::new(&g);
        let op = g.rules.iter().find(|r| r.name == "operation").unwrap();
        let Term::Alternatives { options } = &op.body else {
            panic!()
        };
        let c = r.choice(options).unwrap();
        let Decision::Test {
            expected, default, ..
        } = c.decision
        else {
            panic!()
        };
        assert_eq!(default, None);
        assert_eq!(
            expected,
            "\"Add:\", \"Replace:\", \"Change:\", \"Use\", \"Move\" or \"Remove\""
        );
    }

    #[test]
    fn lists_are_read_once_then_decided() {
        let g = patch();
        let r = Reading::new(&g);
        let models = g.rules.iter().find(|r| r.name == "models").unwrap();
        let Term::Alternatives { options } = &models.body else {
            panic!()
        };
        let c = r.choice(options).unwrap();
        assert_eq!(c.prefix.len(), 2);
        assert!(matches!(
            c.decision,
            Decision::Test {
                default: Some(1),
                ..
            }
        ));
    }

    #[test]
    fn undecided_choices_are_refused() {
        let g = parse_ebnf("x", "a returns A = #B \"a\" \"b\" | #C \"a\" \"b\" ;").unwrap();
        let found = check(&g);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("same 2 words"), "{found:?}");
        let g = parse_ebnf(
            "x",
            "a returns A = \"a\" x=TUML_MODEL \"c\" | \"a\" y=TUML_MODEL \"d\" ;",
        )
        .unwrap();
        assert!(check(&g)[0].contains("cannot be told apart"));
        let g = parse_ebnf("x", "a returns A = { [ x=TUML_MODEL ] } ;").unwrap();
        assert!(check(&g)[0].contains("may read nothing"));
        let g = parse_ebnf("x", "a returns A = x=FOO ;").unwrap();
        assert_eq!(
            check(&g),
            vec!["a: no reader for the class FOO".to_string()]
        );
    }
}
