//! Models read by the parser compiled from their printing grammar (step
//! 56b, `generated/self/rust/model_parser.rs`), back to back with the
//! hand-written model parser on every model of the repository (`model/`,
//! with every session's model before and after its patch) and every
//! ```` ```tuml ```` example of the documentation, and on malformed
//! models. The compiled parser reads the head, decides each declaration
//! from its first words, and reads the frames of classes and their
//! attributes, derived values, rules, operations and instances, the names
//! ending where the grammar says; the rest is left to the hand-written
//! parser (`? parsed … ?`).
//!
//! What both read is the same syntax tree, every position included, so
//! the same IR. Their errors are compared too: the differences are listed
//! in [`DIFFERENT`], each with why, so that a new one fails.

use std::path::{Path, PathBuf};

use super::{expected_at_end_by_hand, parse_model, parse_model_recovering};
use crate::tuml::Error;
use crate::tuml::lexer::{self, Tok, Token};
use crate::tuml::resolve::resolve_all_with;
use crate::tuml::syntax::{Document, Expected, model_reading};
use crate::tuml::target::is_target;
use crate::tuml::transformation::is_transformation;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if ![
                "target",
                ".git",
                ".claude",
                "node_modules",
                "book",
                "downloads",
            ]
            .contains(&name)
            {
                files(&p, ext, out);
            }
        } else if p.extension().is_some_and(|e| e == ext) {
            out.push(p);
        }
    }
}

/// Whether `text` is a model (not a target model or a transformation).
fn is_model(text: &str) -> bool {
    !is_target(text) && !is_transformation(text)
}

/// Every model of the repository and of the documentation, with where it
/// is.
fn corpus() -> Vec<(String, String)> {
    let root = Path::new(ROOT);
    let mut out = Vec::new();
    let mut found = Vec::new();
    files(&root.join("model"), "tuml", &mut found);
    for f in found {
        let text = std::fs::read_to_string(&f).unwrap();
        if is_model(&text) {
            out.push((f.display().to_string(), text));
        }
    }
    let mut docs = vec![root.join("README.md")];
    files(&root.join("docs"), "md", &mut docs);
    for f in docs {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut lines = text.lines().enumerate();
        let mut nested = false;
        while let Some((n, line)) = lines.next() {
            if line.trim().starts_with("````") {
                nested = !nested;
                continue;
            }
            if nested || line.trim() != "```tuml" {
                continue;
            }
            let mut block = String::new();
            for (_, l) in lines.by_ref() {
                if l.trim() == "```" {
                    break;
                }
                block.push_str(l);
                block.push('\n');
            }
            if is_model(&block) {
                out.push((format!("{}:{}", f.display(), n + 1), block));
            }
        }
    }
    out
}

/// What a parser made of a text: the model, or its first error; and,
/// recovering, every error with what was read.
struct Reading {
    strict: Result<Document, Error>,
    recovered: (Option<Document>, Vec<Error>),
}

type Reader = fn(&[Token]) -> Result<Document, Error>;
type Recovering = fn(&[Token]) -> (Option<Document>, Vec<Error>);

fn both(text: &str) -> Option<(Reading, Reading)> {
    let tokens = lexer::tokenize(text).ok()?;
    let read = |strict: Reader, recovering: Recovering| Reading {
        strict: strict(&tokens),
        recovered: recovering(&tokens),
    };
    Some((
        read(parse_model, parse_model_recovering),
        read(model_reading::parse, model_reading::parse_recovering),
    ))
}

/// What an error says it expected (`"a" or "b"`), and what it found.
fn parts(message: &str) -> (Vec<&str>, &str) {
    let (expected, found) = message
        .strip_prefix("expected ")
        .and_then(|m| m.split_once(", found "))
        .unwrap_or((message, ""));
    (expected.split('"').skip(1).step_by(2).collect(), found)
}

/// What the hand-written parser offers and the compiled one does not, and
/// why: what an error says, what is not offered there.
const NOT_OFFERED: &[(&str, &str, &str)] = &[
    (
        "an association end name",
        "the",
        "a reading, which comes after the two ends an association has at least",
    ),
    (
        "expected \":\"",
        "a",
        "the article after the `for` left out",
    ),
    (
        "expected \":\"",
        "an",
        "the article after the `for` left out",
    ),
    (
        "expected \"for\"",
        "a",
        "the article after the `for` left out",
    ),
    (
        "expected \"for\"",
        "an",
        "the article after the `for` left out",
    ),
    ("\"one of\"", "one", "an enumeration has no other names"),
];

/// Where the two say different things, and the compiled parser's is the
/// better: what each says, and why.
const BETTER: &[(&str, &str, &str)] = &[
    (
        "expected a whole number (a bound of the range)",
        "expected a whole number",
        "no range is meant",
    ),
    (
        "expected \"gives\"",
        "expected an operation name, found \"for\"",
        "`Operation for a Pool gives …` has no name, `for` is not one",
    ),
    (
        "expected \"gives\"",
        "expected \"for\"",
        "`Operation double a Pump gives …` lacks `for`, and is read on",
    ),
    (
        "expected \":\"",
        "expected \"for\"",
        "`Query late a Pump:` lacks `for`, and is read on",
    ),
    (
        "expected a declaration",
        "expected \"weight\", \"applies\"",
        "an item of a preference is misspelt or out of order",
    ),
    (
        "(an association has at least two ends)",
        "expected an association end name, found \"the\"",
        "a reading where an end is due is said there, not after it",
    ),
    (
        "expected an association end name",
        "expected another end",
        "after two ends, a reading may come too",
    ),
    (
        "expected \"on\"",
        "expected a state name",
        "after `- states:` a state is due, not a transition",
    ),
    (
        "expected \".\", found \"a\"",
        "expected \"and\", found \"a\"",
        "`is an actor a kind of Viewer`: the `and` left out is the repair",
    ),
];

/// Whether the compiled parser's error is as good as the hand-written
/// one's: at the same place, saying the same or naming all it names and
/// more, and offering for repair all it offers; or further, since what
/// comes before is then all as the grammar has it.
fn as_good(hand: &Error, compiled: &Error) -> bool {
    if compiled.pos > hand.pos {
        return true;
    }
    if better(hand, compiled) {
        return true;
    }
    let (h, hf) = parts(&hand.message);
    let (c, cf) = parts(&compiled.message);
    let names_all = !h.is_empty()
        && (hf == cf || hf.is_empty())
        && h.iter().all(|w| c.iter().any(|x| x.starts_with(w)));
    hand.pos == compiled.pos
        && (compiled.message.starts_with(&hand.message) || names_all)
        && hand.expected.iter().all(|e| {
            compiled.expected.contains(e)
                || NOT_OFFERED.iter().any(|(says, word, _)| {
                    hand.message.contains(says) && *e == Expected::Word((*word).into())
                })
        })
}

fn better(hand: &Error, compiled: &Error) -> bool {
    BETTER
        .iter()
        .any(|(h, c, _)| hand.message.contains(h) && compiled.message.contains(c))
}

fn said(errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| {
            format!(
                "\n      {}:{} {} {:?}",
                e.pos.line, e.pos.column, e.message, e.expected
            )
        })
        .collect()
}

/// How the compiled parser's reading of a text is worse than the
/// hand-written one's, if it is.
fn worse(text: &str) -> Option<String> {
    let (hand, compiled) = both(text)?;
    let tell = |what: &str| {
        let show = |r: &Reading| {
            format!(
                "{} recovering:{}",
                said(
                    r.strict
                        .as_ref()
                        .err()
                        .map(std::slice::from_ref)
                        .unwrap_or(&[])
                ),
                said(&r.recovered.1)
            )
        };
        // The lines around the first error.
        let line = [&hand, &compiled]
            .iter()
            .flat_map(|r| &r.recovered.1)
            .map(|e| e.pos.line as usize)
            .min()
            .unwrap_or(1);
        let shown: String = text
            .lines()
            .enumerate()
            .filter(|(i, _)| (line.saturating_sub(2)..line + 2).contains(&(i + 1)))
            .map(|(i, l)| format!("\n   {}| {l}", i + 1))
            .collect();
        Some(format!(
            "{what}{shown}\n   by hand:{}\n   compiled:{}",
            show(&hand),
            show(&compiled)
        ))
    };
    match (&hand.strict, &compiled.strict) {
        (Ok(h), Ok(c)) if h == c => {}
        (Ok(_), Ok(_)) => return tell("read otherwise"),
        (Err(h), Err(c)) if as_good(h, c) => {}
        (Err(_), Err(_)) => return tell("a worse first error"),
        _ => return tell("read by one only"),
    }
    let (h, c) = (&hand.recovered, &compiled.recovered);
    if h.0.is_some() != c.0.is_some() {
        return tell("the head read by one only");
    }
    // Each error of the hand-written parser, in order, among the compiled
    // one's, which may report more: it recovers in more places.
    if let (Err(h), Err(c)) = (&hand.strict, &compiled.strict)
        && better(h, c)
    {
        return None;
    }
    let mut rest = c.1.iter();
    if !h.1.iter().all(|e| rest.any(|x| as_good(e, x))) {
        return tell("recovering, an error is lost");
    }
    if h.1.len() == c.1.len() && h.1.is_empty() && h.0 != c.0 {
        return tell("recovering, read otherwise");
    }
    let count = |d: &Option<Document>| d.as_ref().map_or(0, |d| d.decls.len());
    if count(&h.0) > count(&c.0) {
        return tell("recovering, a declaration is lost");
    }
    None
}

#[test]
fn every_model_is_read_the_same() {
    let corpus = corpus();
    assert!(corpus.len() > 300, "{} models", corpus.len());
    let mut resolved = 0;
    for (at, text) in &corpus {
        if let Some(w) = worse(text) {
            panic!("{at}: {w}");
        }
        let tokens = lexer::tokenize(text).unwrap();
        if let Ok(doc) = model_reading::parse(&tokens)
            && let Ok(a) = resolve_all_with(&doc, &[])
        {
            let hand = parse_model(&tokens).unwrap();
            assert_eq!(resolve_all_with(&hand, &[]).unwrap(), a, "{at}");
            resolved += 1;
        }
    }
    eprintln!(
        "{} models read alike, {resolved} resolved alone",
        corpus.len()
    );
    assert!(resolved > 200, "{resolved} resolved");
}

/// Malformed models, each a declaration of the model language broken in
/// one place, the parts the compiled parser reads first.
const MALFORMED: &[&str] = &[
    // The head.
    "Model shop, version 1.\n",
    "Model Shop version 1.\n",
    "Model Shop, version one.\n",
    "Model Shop, version 99999999999999999999.\n",
    "Model Shop, version 1\n",
    "Model Shop, version 1, uses.\n",
    "Model Shop, version 1, uses Common and.\n",
    "Model Shop, version 1.\n> Shop.\n> More.\nA Pump has:\n  - rate: integer\n",
    // Declarations.
    "Model M, version 1.\nPump has:\n  - rate: integer\n",
    "Model M, version 1.\nthe rate of a Pump is 1.\n",
    "Model M, version 1.\nA pump has:\n  - rate: integer\n",
    "Model M, version 1.\nA Pump has\n  - rate: integer\n",
    "Model M, version 1.\nA Pump has no attribute.\n",
    "Model M, version 1.\nA Pump is a kind Device.\n",
    "Model M, version 1.\nA Pump is an abstract kind of device.\n",
    "Model M, version 1.\nA Pump is abstract and has:\n  - rate: integer\n",
    "Model M, version 1.\nA Pump, also called Engine, has:\n  - rate: integer\n",
    "Model M, version 1.\nA Pump, also called engine, has:\n  - rate: integer\n",
    "Model M, version 1.\nA Pump, also called Engine has:\n  - rate: integer\n",
    "Model M, version 1.\nA Pump, also called Engine, is one of: A, B.\n",
    "Model M, version 1.\nA Pump has:\n  rate: integer\n",
    "Model M, version 1.\nA Pump has:\n  - Rate: integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integr\n",
    "Model M, version 1.\nA Pump has:\n  - the rate: integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate, also called: integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate, called speed: integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer from 0 to 9, initially\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer from 0 to 9, 3\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\n  > The rate.\n  - flow: integer\n  -\n",
    "Model M, version 1.\nA Pump has:\n  - rate followed by: integer\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double of Pump is the rate.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double a Pump is the rate.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double of a Pump the rate.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double of a Pump is the rate\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double of a pump is the rate.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe of a Pump is the rate.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule positive for a Pump:\n  the rate is at least 0.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"Positive\" for a Pump:\n  the rate is at least 0.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"positive\" a Pump:\n  the rate is at least 0.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"positive\" for a Pump\n  the rate is at least 0.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"positive\" for a Pump with x integer:\n  the rate is at least 0.\n",
    "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"positive\" for a Pump:\n  the rate is at least.\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer.\n",
    "Model M, version 1.\nOperation double with x (integer) integer.\n",
    "Model M, version 1.\nOperation double with x integer gives integer.\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer or.\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer, decreasing x:\n  - 1 otherwise\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer, decreasing the x.\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer:\n  - 1\n",
    "Model M, version 1.\nOperation double with x (integer) gives integer:\n  1 otherwise\n",
    "Model M, version 1.\nOperation double for Pump gives integer.\n",
    "Model M, version 1.\nOperation gives integer.\n",
    "Model M, version 1.\nOperation double is defined in cod.\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den has:\n  - area 3\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den has:\n  - area:\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den has\n  - area: 3\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room den.\n",
    "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den has:\n  area: 3\n",
    // What the hand-written parser reads behind the compiled one.
    "Model M, version 1.\nA Mode is one of Eco, Normal.\n",
    "Model M, version 1.\nState machine Life for an Order\n  - states: A\n",
    "Model M, version 1.\nAssociation Owns\n  - a: Pump\n",
    "Model M, version 1.\nQuery all pumps:\n  each Pump\n",
    "Model M, version 1.\nRequirement safe:\n  - Pump\n",
    "Model M, version 1.\nPreference \"x\" a Room:\n  true.\n",
    // Examples (step 65k).
    "Model M, version 1.\nExamples a b:\n  - it refuses\n",
    "Model M, version 1.\nExamples of \"a\":\n  - it refuses\n",
    "Model M, version 1.\nExamples of a run:\n  - \"x\" is one\n",
    "Model M, version 1.\nExamples of a b\n  - it refuses\n",
    "Model M, version 1.\nExamples of half, checking x:\n  - it refuses\n",
    "Model M, version 1.\nExamples of half:\n",
    "Model M, version 1.\nExamples of half:\n  - gives 3\n",
    "Model M, version 1.\nExamples of half:\n  - it is 3\n",
    "Model M, version 1.\nExamples of half:\n  - with 3, it gives 3\n",
    "Model M, version 1.\nExamples of half:\n  - with 3 as n, it gives 3\n",
    "Model M, version 1.\nExamples of half:\n  - with 3 as the n it gives 3\n",
    "Model M, version 1.\nExamples of half:\n  - with 3 and as the n, it gives 3\n",
    "Model M, version 1.\nExamples of a Run:\n  - \"x\"\n",
    "Model M, version 1.\nExamples of a Run:\n  - \"x\" is\n",
    "Model M, version 1.\nExamples of a Run:\n  - \"x\" is not\n",
    // Scenarios (step 65h).
    "Model M, version 1.\nScenario a for a Pump:\n  - on start\n",
    "Model M, version 1.\nScenario \"A b\" for a Pump:\n  - on start\n",
    "Model M, version 1.\nScenario \"a b\" a Pump:\n  - on start\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump\n  - on start\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump, checking:\n  - on start\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - given the x is 3\n  - on start\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - given the x is equal to 3\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - start\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start with 3\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start with 3 as x\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start then it is On\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start, then it On\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start, then it is on\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - on start, then it is On and\n",
    "Model M, version 1.\nScenario \"a b\" for a Pump:\n  - after 3, then it is On\n",
    // Several errors, each in its declaration.
    "Model M, version 1.\nA Pump has:\n  - rate integer\nA Valve has:\n  - Flow: integer\nThe double of a Pump is.\nA Tank has:\n  - level: integer\n",
];

/// The malformed models whose errors are worse, and why: none.
#[test]
fn malformed_models_are_refused_as_well() {
    let found: Vec<String> = MALFORMED.iter().filter_map(|t| worse(t)).collect();
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
}

/// The texts of the corpus broken in one word: left out, doubled,
/// misspelt, or another one in its place. Every error is as good as the
/// hand-written parser's.
#[test]
fn broken_models_are_refused_as_well() {
    let mut tried = 0;
    let mut found: Vec<String> = Vec::new();
    let mut count = 0;
    let mut kinds = std::collections::BTreeSet::new();
    for (at, text) in corpus() {
        if text.len() > 6000 {
            continue;
        }
        let words: Vec<(usize, &str)> = words(&text);
        for (n, (i, w)) in words.iter().enumerate() {
            let broken = |by: &str| format!("{}{by}{}", &text[..*i], &text[i + w.len()..]);
            // Each word in one way, all ways in turn.
            let t = match (n + text.len()) % 6 {
                0 | 1 => broken(""),
                2 => broken(&format!("{w} {w}")),
                3 => broken("foo"),
                4 => broken("Foo"),
                _ => broken(words[(n * 7 + 3) % words.len()].1),
            };
            tried += 1;
            if let Some(why) = worse(&t) {
                count += 1;
                // Each kind of difference once.
                let kind: String = why
                    .lines()
                    .filter(|l| l.starts_with("      ") || !l.starts_with(' '))
                    .map(|l| l.split_once(' ').map_or(l, |l| l.1.trim_start()))
                    .map(|l| l.split_once(' ').map_or(l, |l| l.1))
                    .map(|l| l.split(", found").next().unwrap_or(l))
                    .collect();
                if kinds.insert(kind) && found.len() < 40 {
                    found.push(format!("{at} {w:?}: {why}"));
                }
            }
        }
    }
    eprintln!("{tried} broken models");
    assert!(tried > 5000, "{tried}");
    assert!(
        found.is_empty(),
        "{count} of {tried}:\n{}",
        found.join("\n\n")
    );
}

/// The words and punctuation of `text` outside descriptions, with where
/// they are.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim_start().starts_with('>') {
            let mut from = None;
            for (i, c) in line.char_indices() {
                if c.is_alphanumeric() || c == '"' {
                    from.get_or_insert(i);
                    continue;
                }
                if let Some(f) = from.take() {
                    out.push((at + f, &line[f..i]));
                }
                if ":,.()-".contains(c) {
                    out.push((at + i, &line[i..i + 1]));
                }
            }
        }
        at += line.len();
    }
    out
}

/// What only one of the parsers offers, after words that hold the text
/// given, and why.
const OFFERED_BY_HAND: &[(&str, &str)] = &[
    (
        "the",
        "a reading, after fewer than the two ends an association has",
    ),
    ("one", "an enumeration has no other names"),
    ("a", "the article after a `for` left out"),
    ("an", "the article after a `for` left out"),
    ("not", "a kind of text is personal data or secret"),
];
const OFFERED_COMPILED: &[(&str, &str)] = &[
    ("for", "an operation or a query may be `for` a class"),
    ("-", "after an error in an item, the next one"),
    (".", "`A RunId is text`, before what it must say"),
    ("a state name", "after states one a line, another"),
];

/// At every other word of the corpus, the compiled parser offers for
/// completion what the hand-written one does.
#[test]
fn the_same_words_are_offered() {
    let mut tried = 0;
    let mut found = std::collections::BTreeMap::new();
    let known = |e: &Expected, of: &[(&str, &str)]| {
        of.iter().any(|(w, _)| match e {
            Expected::Word(x) => x == w,
            Expected::Symbol(x) => x == w,
            Expected::Upper(x) => x == w,
            _ => false,
        })
    };
    for (at, text) in corpus() {
        if text.len() > 5000 {
            continue;
        }
        for (i, _) in words(&text).into_iter().step_by(2) {
            let Ok(tokens) = lexer::tokenize(&text[..i]) else {
                continue;
            };
            tried += 1;
            let mut hand = expected_at_end_by_hand(&tokens);
            let mut compiled = model_reading::expected_at_end(&tokens);
            // The hand-written parser looks past a `-`, a comma or a
            // parenthesis, then ends the declaration before it: a new one
            // cannot begin there.
            if matches!(
                tokens.iter().rev().nth(1),
                Some(Token {
                    tok: Tok::Dash | Tok::Comma | Tok::LParen,
                    ..
                })
            ) {
                for offered in [&mut hand, &mut compiled] {
                    offered.retain(|e| {
                        *e != Expected::End
                            && !matches!(e, Expected::Word(w)
                                if crate::model_parser::BLOCK_STARTS.contains(&w.as_str()))
                    });
                }
            }
            let only = |a: &[Expected], b: &[Expected], of: &[(&str, &str)]| -> Vec<Expected> {
                a.iter()
                    .filter(|e| !b.contains(e) && !known(e, of))
                    .cloned()
                    .collect()
            };
            let missing = only(&hand, &compiled, OFFERED_BY_HAND);
            let more = only(&compiled, &hand, OFFERED_COMPILED);
            if !missing.is_empty() || !more.is_empty() {
                let from = text[..i].char_indices().rev().nth(60).map_or(0, |(i, _)| i);
                found
                    .entry(format!("missing {missing:?}, more {more:?}"))
                    .or_insert(format!("{at}: after {:?}", &text[from..i]));
            }
        }
    }
    assert!(tried > 2000, "{tried}");
    assert!(found.is_empty(), "{found:#?}");
}

/// Work to compare the parsers by (instructions: `valgrind
/// --tool=callgrind` on each, built with `--release`, less `baseline`):
/// the self models, the largest, ten times.
mod timing {
    use super::*;

    /// The self models, from `QED_ROOT` when the test runs elsewhere
    /// than it was built.
    fn texts() -> Vec<String> {
        let root = std::env::var("QED_ROOT").unwrap_or_else(|_| ROOT.to_string());
        let mut found = Vec::new();
        files(&Path::new(&root).join("model/self"), "tuml", &mut found);
        found
            .iter()
            .map(|f| std::fs::read_to_string(f).unwrap())
            .collect()
    }

    fn time(read: fn(&[Token]) -> Result<Document, Error>) {
        let texts = texts();
        for _ in 0..10 {
            for t in &texts {
                let _ = read(&lexer::tokenize(t).unwrap());
            }
        }
    }

    #[test]
    #[ignore]
    fn baseline() {
        assert!(!texts().is_empty());
    }

    /// The part both share: the tokens.
    #[test]
    #[ignore]
    fn lexing() {
        time(|_| Err(Error::at(Default::default(), "")));
    }

    #[test]
    #[ignore]
    fn by_hand() {
        time(parse_model);
    }

    #[test]
    #[ignore]
    fn compiled() {
        time(model_reading::parse);
    }
}
