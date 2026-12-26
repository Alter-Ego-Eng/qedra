//! Transformations read by the parser compiled from their printing grammar
//! (step 56b, `generated/self/rust/transformation_parser.rs`), back to back
//! with the hand-written reader it replaced (the oracle, [`super`]) on every
//! transformation of the repository (`model/`, the documentation's
//! examples, the transformations written in Rust sources), on malformed
//! ones, and on every part of the repository's broken in one word.
//!
//! What both read is the same transformation. No error of the compiled
//! parser is worse ([`as_good`]): it is at the same place and says all the
//! hand-written one's says, or it is further, or it is listed in
//! [`BETTER`] with why. Recovering, its first error is the same, and every
//! part and item without an error is read.

use std::path::{Path, PathBuf};

use crate::transformation::Transformation;
use crate::tuml::lexer::{Token, tokenize};
use crate::tuml::transformation::{is_transformation, reading};
use crate::tuml::{Error, transformation};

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
                "generated",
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

/// The Rust string literals of `text` that hold a transformation.
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("Transformation ") {
        let before = &rest[..i];
        let after = &rest[i..];
        rest = &rest[i + 1..];
        let raw = before.ends_with("r#\"") || before.ends_with("r\"");
        if !raw && !before.ends_with('"') {
            continue;
        }
        let mut s = String::new();
        if raw {
            let end = if before.ends_with("r#\"") {
                "\"#"
            } else {
                "\""
            };
            let Some(j) = after.find(end) else { continue };
            s.push_str(&after[..j]);
        } else {
            let mut chars = after.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => s.push('\n'),
                        Some('t') => s.push('\t'),
                        Some('"') => s.push('"'),
                        Some('\\') => s.push('\\'),
                        Some('\n') => {
                            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                                chars.next();
                            }
                        }
                        Some(other) => {
                            s.push('\\');
                            s.push(other);
                        }
                        None => {}
                    },
                    c => s.push(c),
                }
            }
        }
        // A literal that holds only a head (`"Transformation {name}, …"`)
        // is a format, not a transformation.
        if !s.contains('{') && s.contains(", version ") && s.contains('\n') {
            out.push(s);
        }
    }
    out
}

/// Every transformation of the repository, with where it is.
fn corpus() -> Vec<(String, String)> {
    let root = Path::new(ROOT);
    let mut out = Vec::new();
    let mut found = Vec::new();
    files(&root.join("model"), "tuml", &mut found);
    for f in found {
        let text = std::fs::read_to_string(&f).unwrap();
        if is_transformation(&text) {
            out.push((f.display().to_string(), text));
        }
    }
    let mut docs = vec![root.join("README.md")];
    files(&root.join("docs"), "md", &mut docs);
    for f in docs {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut lines = text.lines().enumerate();
        while let Some((n, line)) = lines.next() {
            if line.trim() != "```tuml" {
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
            if is_transformation(&block) {
                out.push((format!("{}:{}", f.display(), n + 1), block));
            }
        }
    }
    let mut sources = Vec::new();
    files(&root.join("crates"), "rs", &mut sources);
    sources.retain(|f| !f.ends_with("by_hand/back_to_back.rs"));
    for f in sources {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, l) in literals(&text).into_iter().enumerate() {
            out.push((format!("{} (literal {})", f.display(), n + 1), l));
        }
    }
    out
}

/// Malformed transformations, and some written otherwise than canonically.
const ODD: &[&str] = &[
    "",
    "Transformation\n",
    "Transformation x, version 1, from A to B.\n",
    "Transformation T version 1, from A to B.\n",
    "Transformation T, version one, from A to B.\n",
    "Transformation T, version 1.5, from A to B.\n",
    "Transformation T, version 1 from A to B.\n",
    "Transformation T, version 1, A to B.\n",
    "Transformation T, version 1, from A and to B.\n",
    "Transformation T, version 1, from A to B\n",
    "Transformation T, version 1, from A to b.\n",
    "Transformation T, version 1, from A to B.\n> Described.\n",
    "Transformation T, version 1, from A and C to B.\n\nMake an X from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake X from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part:\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part:\n  - name the name of the part\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part:\n  - name: the name of the part\n  - size: 3\n> Described.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part:\n> Described.\n  - name: the name of the part\n    > The name.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X, the key, from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X, the key from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X, key, from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part (the first) and a Part (the second).\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part (first).\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part (the first.\n",
    "Transformation T, version 1, from A and C to B.\n\nMake an X from a Part of C and a D.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part when the size of the part is greater than 0.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part when the size of the part:\n  - n: 1\n",
    "Transformation T, version 1, from A to B.\n\nThe names of a Part are each name of the parts of the part.\n",
    "Transformation T, version 1, from A to B.\n\nThe name of a Part is the first of the names of the part.\n> The first.\n",
    "Transformation T, version 1, from A to B.\n\nThe name of a Part was 3.\n",
    "Transformation T, version 1, from A to B.\n\nThe name a Part is 3.\n",
    "Transformation T, version 1, from A to B.\n\nThe name of Part is 3.\n",
    "Transformation T, version 1, from A to B.\n\nThe name of a Part of B is 3.\n",
    "Transformation T, version 1, from A to B.\n\nThe name of a Part is 3\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part if the size of the part is less than 0: \"negative\".\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part of B at the part of the part if the size of the part is less than 0: \"negative\".\n> Why.\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part if the size of the part is less than 0 \"negative\".\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part when the size of the part is less than 0: \"negative\".\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part if the size of the part is less than 0: \"negative\"\n",
    "Transformation T, version 1, from A to B.\n\nThe n of a Part is 1.\n\nRefuse a Part if the n of the part is equal to 1: \"one\".\n\nMake an X from a Part.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part.\n\nThe n of a Part is 1.\n",
    "Transformation T, version 1, from A to B.\n\nRefuse a Part if the n of the part is equal to 1: \"one\".\n\nThe n of a Part is 1.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part.\n\nRefuse a Part if the n of the part is equal to 1: \"one\".\n",
    "Transformation T, version 1, from A to B.\n\nJunk.\n",
    "Transformation T, version 1, from A to B.\n\nThe n of a Part is 1.\n\nJunk.\n",
    "Transformation T, version 1, from A to B.\n\nMake an X from a Part.\nMake\n",
];

/// Where the two say different things, and the compiled parser's is the
/// better: what each says, and why.
const BETTER: &[(&str, &str, &str)] = &[(
    "expected \"from\", found \",\"",
    "expected \"the\" and the label of the mapping",
    "after a comma a label is meant, and must begin with `the`",
)];

/// What an error says it expected (`"a" or "b"`), and what it found.
fn parts(message: &str) -> (Vec<&str>, &str) {
    let (expected, found) = message
        .strip_prefix("expected ")
        .and_then(|m| m.split_once(", found "))
        .unwrap_or((message, ""));
    (expected.split('"').skip(1).step_by(2).collect(), found)
}

/// Whether the compiled parser's error is as good as the hand-written one's.
fn as_good(hand: &Error, compiled: &Error) -> bool {
    if BETTER
        .iter()
        .any(|(h, c, _)| hand.message.contains(h) && compiled.message.contains(c))
    {
        return true;
    }
    if compiled.pos != hand.pos {
        return compiled.pos > hand.pos;
    }
    let (h, hf) = parts(&hand.message);
    let (c, cf) = parts(&compiled.message);
    hand.message == compiled.message || !h.is_empty() && hf == cf && h.iter().all(|w| c.contains(w))
}

fn read(text: &str) -> Result<Transformation, Error> {
    reading::parse(&tokenize(text)?)
}

/// How the compiled parser's reading of `tokens` is worse than the
/// hand-written one's, if it is; `known` counts the messages that differ.
fn worse(tokens: &[Token], known: &mut usize) -> Option<String> {
    let (hand, compiled) = (super::parse(tokens), reading::parse(tokens));
    let (read, errors) = reading::parse_recovering(tokens);
    if errors.first() != compiled.as_ref().err() {
        return Some(format!(
            "recovering, another first error: {errors:?}\n{:?}",
            compiled.err()
        ));
    }
    match (&hand, &compiled) {
        (Ok(a), Ok(b)) if a == b && read.as_ref() == Some(b) => None,
        (Ok(a), Ok(b)) => Some(format!("read otherwise:\n{a:?}\n{b:?}\n{read:?}")),
        (Err(a), Err(b)) => {
            *known += usize::from(a != b);
            (!as_good(a, b)).then(|| format!("a worse error:\n  {a}\n  {b}"))
        }
        (Ok(_), Err(e)) => Some(format!("refused by the compiled parser only: {e}")),
        (Err(e), Ok(_)) => Some(format!("refused by the hand-written parser only: {e}")),
    }
}

#[test]
fn every_transformation_is_read_the_same() {
    let corpus = corpus();
    let models = corpus
        .iter()
        .filter(|(at, _)| at.ends_with(".tuml"))
        .count();
    assert!(models >= 8, "{models} transformation files");
    let (mut found, mut known, mut read_ok) = (Vec::new(), 0, 0);
    let odd = ODD
        .iter()
        .enumerate()
        .map(|(n, t)| (format!("odd {}", n + 1), t.to_string()));
    for (at, text) in corpus.iter().cloned().chain(odd) {
        let Ok(tokens) = tokenize(&text) else {
            continue;
        };
        read_ok += usize::from(super::parse(&tokens).is_ok());
        found.extend(worse(&tokens, &mut known).map(|w| format!("{at}: {w}")));
    }
    eprintln!(
        "{} transformations, {} odd ones, {read_ok} read; {known} messages differ",
        corpus.len(),
        ODD.len()
    );
    assert!(read_ok > 10, "{read_ok} transformations read");
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
}

/// The parts of a transformation, each with the head before it.
fn alone(text: &str) -> Vec<String> {
    let mut parts = text.split("\n\n");
    let head = parts.next().unwrap_or("");
    std::iter::once(format!("{head}\n"))
        .chain(parts.map(|p| format!("{}\n\n{p}\n", head.lines().next().unwrap_or(""))))
        .collect()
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

/// Every part of the corpus broken in one word: left out, doubled,
/// misspelt, or another one in its place.
#[test]
fn broken_transformations_are_refused_as_well() {
    let (mut tried, mut refused, mut known) = (0, 0, 0);
    let mut found = Vec::new();
    for (at, text) in corpus() {
        for part in alone(&text) {
            let words = words(&part);
            for (n, (i, w)) in words.iter().enumerate() {
                let broken = |by: &str| format!("{}{by}{}", &part[..*i], &part[i + w.len()..]);
                let t = match (n + part.len()) % 6 {
                    0 | 1 => broken(""),
                    2 => broken(&format!("{w} {w}")),
                    3 => broken("foo"),
                    4 => broken("Foo"),
                    _ => broken(words[(n * 7 + 3) % words.len()].1),
                };
                let Ok(tokens) = tokenize(&t) else { continue };
                tried += 1;
                refused += usize::from(super::parse(&tokens).is_err());
                if let Some(why) = worse(&tokens, &mut known)
                    && found.len() < 40
                {
                    found.push(format!("{at} {w:?}: {why}\n{t}"));
                }
            }
        }
    }
    eprintln!("{tried} broken parts, {refused} refused, {known} messages differ");
    assert!(tried > 5000, "{tried}");
    assert!(found.is_empty(), "{}", found.join("\n\n"));
}

/// Every error is reported at once, each at its place, and what has no
/// error is read.
#[test]
fn reading_goes_on_after_an_error() {
    let text = "Transformation T, version 1, from A to B.\n\n\
        The n of a Part 1.\n\n\
        The m of a Part is 2.\n\n\
        Refuse a Part when the m of the part is equal to 1: \"one\".\n\n\
        Make an X from a Part:\n  - name the name of the part\n  - size: 3\n  - m:\n  - n: 4\n\n\
        Junk.\n\n\
        Make a Y from a Part.\n";
    let errors: Vec<String> = transformation::parse_all(text)
        .unwrap_err()
        .iter()
        .map(|e| e.to_string())
        .collect();
    assert_eq!(
        errors,
        [
            "line 3, column 17: expected \"is\" or \"are\", found 1",
            "line 7, column 15: expected \"if\", found \"when\"",
            "line 10, column 10: expected \":\", found \"the\"",
            "line 13, column 3: expected a value, found \"-\"",
            "line 15, column 1: expected \"The\", \"Refuse\", \"Make\" or the end of the text, found \"Junk\"",
        ]
    );
    let (read, _) = reading::parse_recovering(&tokenize(text).unwrap());
    let read = read.unwrap();
    assert_eq!((read.derived.len(), read.refusals.len()), (1, 0));
    assert_eq!(read.mappings.len(), 2);
    let fields: Vec<&str> = read.mappings[0]
        .items
        .iter()
        .map(|i| i.field.as_str())
        .collect();
    assert_eq!(fields, ["size", "n"]);
}

/// The grammar is read, with its values and conditions left to the
/// transformation parser: `qed grammar
/// model/grammar/transformation.print.ebnf --check --metamodel
/// model/self/transformation.tuml`.
#[test]
fn the_transformation_grammar_checks_for_reading() {
    let text =
        std::fs::read_to_string(format!("{ROOT}/model/grammar/transformation.print.ebnf")).unwrap();
    let g = crate::grammar::printing::parse_ebnf("transformation.print", &text).unwrap();
    assert_eq!(g.parsed, ["term", "condition", "primary"]);
    assert!(crate::grammar::reading::is_read(&g));
    assert_eq!(crate::grammar::reading::check(&g), Vec::<String>::new());
    // Left to the grammar, the values cannot be read: a condition begins
    // with a value whose end only the words after it tell.
    let mut whole = g.clone();
    whole.parsed.clear();
    let found = crate::grammar::reading::check(&whole);
    assert!(
        found.iter().any(|f| f.starts_with("condition: ")),
        "{found:?}"
    );
    // Printed, the grammar keeps the mark.
    assert!(crate::grammar::printing::to_ebnf(&g).contains("? parsed term, condition, primary ?"));
}

/// Work to compare the parsers by (instructions: `valgrind
/// --tool=callgrind` on each, built with `--release`, less `baseline`).
mod timing {
    use super::*;

    fn texts() -> Vec<String> {
        corpus().into_iter().map(|(_, t)| t).collect()
    }

    #[test]
    #[ignore]
    fn baseline() {
        assert!(!texts().is_empty());
    }

    #[test]
    #[ignore]
    fn by_hand() {
        let texts = texts();
        for _ in 0..10 {
            for t in &texts {
                let _ = tokenize(t).map(|t| super::super::parse(&t));
            }
        }
    }

    #[test]
    #[ignore]
    fn compiled() {
        let texts = texts();
        for _ in 0..10 {
            for t in &texts {
                let _ = read(t);
            }
        }
    }
}
