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
//! - `x=ABSENT` and `x+=END` read nothing, nor do the classes a reader
//!   knows as tests (`TUML_OWN_VARIABLE`): they say when to print;
//! - a rule the grammar names `? parsed … ?` is read by the language's own
//!   parser, as a class of words is: its body only prints;
//! - what the grammar says a reader expects (`? expected a class name ?`)
//!   is what an error calls the part after it or, as the last alternative
//!   of a choice, what the choice says when no other begins;
//! - a flag of one word (`many?="are"`) or of several (`refuses?=( "or"
//!   "refuses" )`) is read as those words, and is true when read;
//! - a name of several words (a class the reader reads as a name,
//!   `TUML_LOWER`) ends at a word of the language, before the phrases the
//!   grammar lists (`? names end before "followed" "by", "that" ?`), and
//!   where the next words (two at most) begin what its rule reads after
//!   it: its follow, which the compiled parser gives the reader;
//! - alternatives that begin with the same terms read them once, then
//!   are decided by the next words, tried in the grammar's order: as few
//!   as tell them apart, at most the language's `lookahead` (two; five for
//!   the kinds of declarations of a model, `A Viewer is an actor`). A class
//!   of words is tested at the next word, or past it when it is one word
//!   the reader can test there (`TUML_UPPER`), or as the words it is made
//!   of (`A` or `An`). When none is there, the last alternative that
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

/// The most words a choice may look ahead, for most languages.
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
        /// What was expected: from the next word on, and at `offset`.
        expected: String,
        there: String,
    },
    /// Read the terms these alternatives begin with once, then decide
    /// between what is left of each: the alternatives begin alike, and no
    /// words the reader may look at tell them apart (`A TaxCode, also
    /// called …, is text` and `A Customer, also called …, has`).
    Shared {
        prefix: Vec<Term>,
        /// The alternatives, and what is left of each.
        rests: Vec<(usize, Vec<Term>)>,
        /// Between the `rests`, by their places.
        then: Box<Decision>,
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
    /// The rules left to the language's own parser.
    parsed: Vec<&'g str>,
    /// The classes of words that read nothing.
    tests: &'static [&'static str],
    /// The classes of one word, tested past the next word too.
    ahead: &'static [&'static str],
    /// The classes of several words, which nothing is tested past.
    names: &'static [&'static str],
    /// The classes tested as the words they are made of.
    made_of: Vec<(&'static str, Vec<Vec<Atom>>)>,
    /// The most words a choice may look ahead.
    lookahead: usize,
    /// The grammar of a format of its own (step 50): every class is one
    /// word, tested wherever it stands.
    of_words: bool,
}

/// The parser compiled from a grammar reads with the reader of its
/// language: its classes of words, and those that only test.
pub struct Reader {
    /// The module of the reader, in the model crate.
    pub module: &'static str,
    pub classes: &'static [&'static str],
    pub tests: &'static [&'static str],
    /// The classes of one word that can be tested past the next word.
    pub ahead: &'static [&'static str],
    /// The classes read as names of several words, which end where the
    /// grammar says.
    pub names: &'static [&'static str],
    /// The classes tested as the words, or other classes, they are made
    /// of: each with its alternatives (`TUML_ARTICLE`: `"A"`, `"An"`).
    pub made_of: &'static [(&'static str, &'static [&'static str])],
    /// The most words a choice may look ahead.
    pub lookahead: usize,
}

/// The reader of the language `g` reads: patches (the model language's
/// parser) or transformations. A grammar of another name reads with the
/// model language's classes.
pub fn reader(g: &PrintingGrammar) -> Reader {
    match g.name.as_str() {
        "transformation.print" => Reader {
            module: "crate::tuml::transformation::reading",
            classes: crate::tuml::transformation::reading::CLASSES,
            tests: crate::tuml::transformation::reading::TESTS,
            ahead: &[],
            names: &[],
            made_of: &[],
            lookahead: LOOKAHEAD,
        },
        "tuml.print" => Reader {
            module: "crate::tuml::syntax::model_reading",
            classes: crate::tuml::syntax::model_words::CLASSES,
            tests: &[],
            ahead: crate::tuml::syntax::model_words::AHEAD,
            names: crate::tuml::syntax::model_words::NAMES,
            made_of: crate::tuml::syntax::model_words::MADE_OF,
            lookahead: 5,
        },
        "question.print" | "answer.print" => Reader {
            module: "crate::tuml::syntax::asking",
            classes: crate::tuml::syntax::asking::CLASSES,
            tests: &[],
            ahead: crate::tuml::syntax::asking::AHEAD,
            names: &[],
            made_of: &[],
            lookahead: crate::tuml::syntax::asking::LOOKAHEAD,
        },
        _ => Reader {
            module: "crate::tuml::syntax::reading",
            classes: crate::tuml::syntax::reading::CLASSES,
            tests: &[],
            ahead: &[],
            names: &[],
            made_of: &[],
            lookahead: LOOKAHEAD,
        },
    }
}

/// The items of a sequence, or the term alone.
pub fn items(t: &Term) -> Vec<&Term> {
    match t {
        Term::Sequence { items } => items.iter().collect(),
        t => vec![t],
    }
}

impl<'g> Reading<'g> {
    /// What a rule reads.
    pub fn body(&self, rule: &str) -> Option<&'g Term> {
        self.rules.get(rule).copied()
    }

    pub fn new(g: &'g PrintingGrammar) -> Self {
        let reader = reader(g);
        Reading {
            rules: g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect(),
            parsed: g.parsed.iter().map(String::as_str).collect(),
            tests: reader.tests,
            ahead: reader.ahead,
            names: reader.names,
            made_of: reader
                .made_of
                .iter()
                .map(|(c, of)| (*c, of.iter().map(|p| phrase(p)).collect()))
                .collect(),
            lookahead: reader.lookahead,
            of_words: false,
        }
    }

    /// The rules of a grammar whose every class is one word, read at run time
    /// (the crate `qedra-records`), a choice looking at `lookahead` words at most.
    pub fn of_words(g: &'g PrintingGrammar, lookahead: usize) -> Self {
        Reading {
            rules: g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect(),
            parsed: Vec::new(),
            tests: &[],
            ahead: &[],
            names: &[],
            made_of: Vec::new(),
            lookahead,
            of_words: true,
        }
    }

    fn is_ahead(&self, class: &str) -> bool {
        self.of_words || self.ahead.contains(&class)
    }

    /// Whether `rule` is left to the language's own parser.
    pub fn is_parsed(&self, rule: &str) -> bool {
        self.parsed.contains(&rule)
    }

    /// Whether `class` only tests, reading nothing.
    pub fn is_test(&self, class: &str) -> bool {
        class == "END" || class == "ABSENT" || self.tests.contains(&class)
    }

    /// Terms that read nothing.
    fn silent(&self, t: &Term) -> bool {
        match t {
            Term::Layout { .. } | Term::Case { .. } | Term::Expectation { .. } => true,
            Term::Lexeme { class } => self.is_test(class),
            Term::Assignment { term, .. } => self.silent(term),
            _ => false,
        }
    }

    /// The rules a compiled parser reads: those the first reaches without
    /// passing through a rule left to the language's own parser.
    pub fn compiled(&self, start: &str) -> Vec<&'g str> {
        let mut out: Vec<&'g str> = Vec::new();
        let mut todo = vec![start];
        while let Some(r) = todo.pop() {
            let Some((&name, &body)) = self.rules.get_key_value(r) else {
                continue;
            };
            if out.contains(&name) || self.is_parsed(name) {
                continue;
            }
            out.push(name);
            let mut used = Vec::new();
            refs(body, &mut used);
            todo.extend(used.into_iter().rev());
        }
        out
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
        let atoms = |of: &[Atom]| {
            let mut p = prefix.clone();
            p.extend(of.iter().take(k - p.len()).cloned());
            // Nothing can be tested past a part of several words.
            if let Some(Atom::Class(c)) = p.last()
                && self.lookahead > LOOKAHEAD
                && (self.names.contains(&c.as_str()) || !self.is_ahead(c))
            {
                p.resize(k, Atom::Class(BEYOND.into()));
            }
            p
        };
        let atom = |a: Atom| atoms(&[a]);
        match first {
            t if self.silent(t) => self.walk(rest.to_vec(), k, prefix, out, depth),
            Term::RuleRef { rule } if self.is_parsed(rule) => self.walk(
                rest.to_vec(),
                k,
                atom(Atom::Class(rule.clone())),
                out,
                depth,
            ),
            Term::Literal { text } => {
                self.walk(rest.to_vec(), k, atom(Atom::Word(text.clone())), out, depth)
            }
            Term::Lexeme { class } if self.made_of.iter().any(|m| m.0 == class) => {
                let of = self.made_of.iter().find(|m| m.0 == class).unwrap();
                for words in &of.1 {
                    self.walk(rest.to_vec(), k, atoms(words), out, depth)?;
                }
                Ok(())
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
                for o in options
                    .iter()
                    .filter(|o| !matches!(o, Term::Expectation { .. }))
                {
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
            Term::Layout { .. } | Term::Case { .. } | Term::Expectation { .. } => {
                unreachable!("silent")
            }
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
        // What the grammar says the choice expects, as its last alternative.
        let (options, said) = match options.split_last() {
            Some((Term::Expectation { what }, rest)) => (rest, Some(what.as_str())),
            _ => (options, None),
        };
        let all: Vec<Vec<&Term>> = options.iter().map(items).collect();
        let n = common(&all);
        let prefix = all[0][..n].to_vec();
        let rests: Vec<Vec<&Term>> = all.iter().map(|o| o[n..].to_vec()).collect();
        let mut seqs = Vec::new();
        for (i, r) in rests.iter().enumerate() {
            seqs.push((i, self.sequences(r, self.lookahead)?));
        }
        let decision = self.decide(&seqs, 0, &rests, said)?;
        Ok(Choice {
            prefix,
            rests,
            decision,
        })
    }

    /// The decision between alternatives that no words tell apart: the
    /// terms they begin with, their rules written out, are read once.
    fn shared(&self, which: &[usize], rests: &[Vec<&Term>]) -> Result<Decision, String> {
        // Only the compiler of the model's reader writes them.
        if self.lookahead == LOOKAHEAD || self.of_words {
            return Err(String::new());
        }
        let mut kinds: Vec<Vec<&Term>> = Vec::new();
        let mut all: Vec<Vec<&Term>> = Vec::new();
        for i in which {
            let (case, rest): (Vec<&Term>, Vec<&Term>) = rests[*i]
                .iter()
                .partition(|t| matches!(t, Term::Case { .. }));
            let alone = rest.len() == 1;
            all.push(match rest.as_slice() {
                [Term::RuleRef { rule }] if !self.is_parsed(rule) => self
                    .rules
                    .get(rule.as_str())
                    .map(|b| items(b))
                    .unwrap_or_default(),
                _ => rest,
            });
            // The rule of a kind is the kind's: no need to choose it.
            kinds.push(if alone { Vec::new() } else { case });
        }
        let n = common(&all);
        if n == 0 {
            return Err(String::new());
        }
        let left: Vec<Vec<&Term>> = kinds
            .iter()
            .zip(&all)
            .map(|(k, o)| k.iter().chain(&o[n..]).copied().collect())
            .collect();
        let mut seqs = Vec::new();
        for (i, r) in left.iter().enumerate() {
            seqs.push((i, self.sequences(r, self.lookahead)?));
        }
        let then = self
            .decide(&seqs, 0, &left, None)
            .map_err(|e| format!(", and after what they share, {e}"))?;
        let owned = |t: &[&Term]| t.iter().map(|t| (*t).clone()).collect::<Vec<_>>();
        Ok(Decision::Shared {
            prefix: owned(&all[0][..n]),
            rests: which
                .iter()
                .copied()
                .zip(left.iter().map(|r| owned(r)))
                .collect(),
            then: Box::new(then),
        })
    }

    /// The decision between `options` (each with the words it can begin
    /// with), from the word at `offset`; `said`: what the choice says it
    /// expected.
    fn decide(
        &self,
        options: &[(usize, Vec<Vec<Atom>>)],
        offset: usize,
        rests: &[Vec<&Term>],
        said: Option<&str>,
    ) -> Result<Decision, String> {
        if let [(only, _)] = options
            && (offset > 0 || said.is_none())
        {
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
                .filter(|_| offset > 0 || said.is_none())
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
            if !self.of_words
                && matches!(a, Atom::Class(_))
                && which.len() == 1
                && Some(which[0]) == default
            {
                continue;
            }
            let past = matches!(&a, Atom::Class(c) if offset > 0 && !self.is_ahead(c));
            let several = matches!(&a, Atom::Class(c) if !self.is_ahead(c));
            if past || several && which.len() > 1 {
                let d = self.shared(&which, rests).map_err(|e| {
                    format!(
                        "alternatives {} begin with the class {a:?}, which cannot be told apart{e}",
                        list(&which)
                    )
                })?;
                add(&mut tests, a, d, self.lookahead);
                continue;
            }
            let d = if let [one] = which.as_slice() {
                Decision::Take(*one)
            } else if offset + 1 < self.lookahead {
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
                // Words that all the alternatives share decide nothing.
                match self.decide(&narrowed, offset + 1, rests, said)? {
                    Decision::Test { mut tests, .. }
                        if matches!(tests.as_slice(), [(_, Decision::Shared { .. })]) =>
                    {
                        tests.remove(0).1
                    }
                    d => d,
                }
            } else {
                self.shared(&which, rests).map_err(|e| {
                    format!(
                        "alternatives {} begin with the same {} words{e}",
                        list(&which),
                        self.lookahead
                    )
                })?
            };
            add(&mut tests, a, d, self.lookahead);
        }
        let shown: Vec<usize> = options.iter().map(|o| o.0).collect();
        let there = phrases(options, offset, offset);
        Ok(Decision::Test {
            offset,
            tests,
            default,
            expected: match said {
                Some(what) if offset == 0 => what.to_string(),
                _ if offset == 0 => expected(&shown, rests),
                _ => phrases(options, 0, offset),
            },
            there,
        })
    }
}

/// Adds a test: words that lead to the same decision are tested together.
fn add(tests: &mut Vec<(Vec<Atom>, Decision)>, a: Atom, d: Decision, lookahead: usize) {
    let same = if lookahead > LOOKAHEAD {
        tests.iter_mut().find(|t| t.1 == d)
    } else {
        let take = matches!(d, Decision::Take(_));
        tests.last_mut().filter(|t| take && t.1 == d)
    };
    match same {
        Some((atoms, _)) => atoms.push(a),
        None => tests.push((vec![a], d)),
    }
}

/// How many terms `all` begin with alike.
fn common(all: &[Vec<&Term>]) -> usize {
    (0..)
        .take_while(|&n| {
            all.iter().all(|o| {
                o.get(n)
                    .is_some_and(|t| !matches!(t, Term::Case { .. }) && *t == all[0][n])
            })
        })
        .count()
}

/// What stands for the words after a part of several words, which no
/// decision can test.
const BEYOND: &str = "BEYOND";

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

/// What a choice decided past the next word says it expected: the
/// phrases of words its alternatives begin with (`"is an"`, `"is a"`).
fn phrases(options: &[(usize, Vec<Vec<Atom>>)], from: usize, offset: usize) -> String {
    let mut words: Vec<String> = Vec::new();
    for (_, seqs) in options {
        for s in seqs {
            let phrase: Option<Vec<&str>> = s.get(from..=offset).and_then(|s| {
                s.iter()
                    .map(|a| match a {
                        Atom::Word(w) => Some(w.as_str()),
                        Atom::Class(_) => None,
                    })
                    .collect()
            });
            if let Some(p) = phrase {
                let w = format!("\"{}\"", p.join(" "));
                if !words.contains(&w) {
                    words.push(w);
                }
            }
        }
    }
    match words.split_last() {
        None => "a word".into(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

/// The rules `t` refers to, in order, each once.
pub fn refs<'t>(t: &'t Term, out: &mut Vec<&'t str>) {
    match t {
        Term::RuleRef { rule } => {
            if !out.contains(&rule.as_str()) {
                out.push(rule);
            }
        }
        Term::Assignment { term, .. } | Term::Optional { term } | Term::Repetition { term } => {
            refs(term, out)
        }
        Term::Sequence { items } => items.iter().for_each(|i| refs(i, out)),
        Term::Alternatives { options } => options.iter().for_each(|o| refs(o, out)),
        _ => {}
    }
}

/// What reading `g` would refuse: a class no reader knows, a choice the
/// next [`LOOKAHEAD`] words do not decide, an optional part or repetition
/// that may read nothing, a rule left to the parser that is not one. The
/// rules left to the language's own parser, and those only they reach,
/// are not read.
pub fn check(g: &PrintingGrammar) -> Vec<String> {
    let reading = Reading::new(g);
    let classes = reader(g).classes;
    let mut out = Vec::new();
    for p in &g.parsed {
        if !g.rules.iter().any(|r| &r.name == p) {
            out.push(format!("? parsed ?: no rule {p}"));
        }
    }
    let compiled = reading.compiled(&g.start);
    for r in g
        .rules
        .iter()
        .filter(|r| compiled.contains(&r.name.as_str()))
    {
        walk_check(&reading, classes, &r.name, &r.body, &mut out);
    }
    out
}

fn walk_check(reading: &Reading, classes: &[&str], rule: &str, t: &Term, out: &mut Vec<String>) {
    match t {
        Term::Lexeme { class } => {
            if !reading.is_test(class) && !classes.contains(&class.as_str()) {
                out.push(format!("{rule}: no reader for the class {class}"));
            }
        }
        Term::Assignment { term, operator, .. } => {
            if *operator == AssignOperator::SetFlag && !words(term) {
                out.push(format!(
                    "{rule}: a flag (?=) is read only as words or punctuation"
                ));
            }
            walk_check(reading, classes, rule, term, out);
        }
        Term::Sequence { items } => {
            for i in items {
                walk_check(reading, classes, rule, i, out);
            }
        }
        Term::Alternatives { options } => {
            if let Err(e) = reading.choice(options) {
                out.push(format!("{rule}: {e}"));
            }
            for (i, o) in options.iter().enumerate() {
                if matches!(o, Term::Expectation { .. }) && i + 1 < options.len() {
                    out.push(format!(
                        "{rule}: what a choice expects is its last alternative"
                    ));
                }
                walk_check(reading, classes, rule, o, out);
            }
        }
        Term::Optional { term } | Term::Repetition { term } => {
            if let Err(e) = reading.starts(term) {
                out.push(format!("{rule}: {e}"));
            }
            walk_check(reading, classes, rule, term, out);
        }
        Term::Literal { .. }
        | Term::RuleRef { .. }
        | Term::Layout { .. }
        | Term::Case { .. }
        | Term::Expectation { .. } => {}
    }
}

/// Whether `t` is words or punctuation only, as a flag is read.
pub fn words(t: &Term) -> bool {
    match t {
        Term::Literal { .. } => true,
        Term::Sequence { items } => items
            .iter()
            .all(|i| matches!(i, Term::Literal { .. } | Term::Layout { .. })),
        _ => false,
    }
}

/// The phrases before which every name ends, as the grammar lists them
/// (`"followed" "by"`, `"in" TUML_UNIT`): each a list of words and
/// classes of words.
pub fn name_ends(g: &PrintingGrammar) -> Vec<Vec<Atom>> {
    g.name_ends.iter().map(|e| phrase(e)).collect()
}

/// A phrase as the grammar writes it: words in quotes, and classes.
fn phrase(text: &str) -> Vec<Atom> {
    text.split_whitespace()
        .map(
            |w| match w.strip_prefix('"').and_then(|w| w.strip_suffix('"')) {
                Some(w) => Atom::Word(w.to_string()),
                None => Atom::Class(w.to_string()),
            },
        )
        .collect()
}

/// Whether `g` is meant to be read: it uses a class of words the
/// model language's reader knows (`TUML_MODEL`), or leaves rules to a
/// language's own parser.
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
    !g.parsed.is_empty() || g.rules.iter().any(|r| uses(&r.body))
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
            "\"Add:\", \"Replace:\", \"Change:\", \"Use\", \"Move\", \"Written\" or \"Remove\""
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

    /// Kinds that no words tell apart but that begin alike are read once,
    /// then decided; other choices are tested word by word, a class of
    /// words as the words it is made of.
    #[test]
    fn kinds_that_begin_alike_are_read_once() {
        let g = parse_ebnf(
            "tuml.print",
            "block returns Block = #A a | #B b | #C c | ? expected a declaration ? ;\n\
             a returns A = article=TUML_ARTICLE name=TUML_UPPER [ \",\" other=TUML_UPPER \",\" ] \"is\" \"text\" ;\n\
             b returns B = article=TUML_ARTICLE name=TUML_UPPER [ \",\" other=TUML_UPPER \",\" ] \"has\" ;\n\
             c returns C = \"A\" \"text\" \"has\" ;",
        )
        .unwrap();
        assert_eq!(check(&g), Vec::<String>::new());
        let r = Reading::new(&g);
        let Term::Alternatives { options } = &g.rules[0].body else {
            panic!()
        };
        let Decision::Test {
            tests, expected, ..
        } = r.choice(options).unwrap().decision
        else {
            panic!()
        };
        assert_eq!(expected, "a declaration");
        let word = |w: &str| vec![Atom::Word(w.into())];
        assert_eq!(tests[0].0, word("A"));
        assert_eq!(tests[1].0, word("An"));
        // `An`, a capitalised name, then `,`: the first three parts are
        // read once, and `is` or `has` decides.
        let Decision::Test { tests, .. } = &tests[1].1 else {
            panic!()
        };
        let Decision::Test { tests, .. } = &tests[0].1 else {
            panic!("{tests:?}")
        };
        let comma = tests.iter().find(|t| t.0 == word(",")).unwrap();
        let Decision::Shared { prefix, rests, .. } = &comma.1 else {
            panic!("{comma:?}")
        };
        assert_eq!((prefix.len(), rests.len()), (3, 2));
    }
}
