//! Transformations read by the parser compiled from their printing grammar
//! (step 56b, `generated/self/rust/transformation_parser.rs`), back to back
//! with the hand-written transformation parser on every transformation of
//! the repository (`model/`, the documentation's examples, the
//! transformations written in Rust sources) and on malformed ones. The
//! compiled parser reads the head, derived attributes, refusals, mappings,
//! sources and items; the values and conditions are left to the
//! hand-written parser (`? parsed term, condition, primary ?`).
//!
//! What both read is the same transformation. Their errors are compared
//! too, and the differences are those the grammar's own words make: they
//! are listed in [`DIFFERENT`], each with why, so that a new one fails.

use std::path::{Path, PathBuf};

use tuml::tuml::transformation::{is_transformation, parse, reading::read};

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
    sources.retain(|f| !f.ends_with("tests/transformation_read.rs"));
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

/// The differences the compiled parser's errors are known to have, each
/// a part of the error message by hand and the compiled one's: where the
/// hand-written parser says more than the grammar's words, or reads an
/// order the grammar does not write.
const DIFFERENT: &[(&str, &str, &str)] = &[
    // After the head, the hand-written parser names every word that may
    // come; the grammar reads derived attributes, then refusals, then
    // mappings until the end, so says what a mapping begins with.
    (
        "expected \"The\", \"Refuse\", \"Make\" or the end of the text",
        "expected \"Make\"",
        "the parts of a transformation in another order, or junk",
    ),
    // The punctuation of a mapping, a refusal and a label: the
    // hand-written parser says what comes with it.
    (
        "expected \":\" (or \".\" when the made class has no attributes)",
        "expected \":\" or \".\"",
        "a mapping's colon",
    ),
    (
        "expected \":\" and the reason",
        "expected \":\"",
        "a refusal's colon",
    ),
    (
        "expected \",\" after the label",
        "expected \",\"",
        "a label's comma",
    ),
    (
        "expected \"-\" and an attribute of the made class",
        "expected \"-\"",
        "a mapping with no item",
    ),
    // A label is told by its comma and `the`; an optional part is entered
    // by its first word, so the compiled parser reads a label after any
    // comma there.
    (
        "expected \"from\", found \",\"",
        "expected \"the\"",
        "a comma without a label",
    ),
];

/// Whether the compiled parser refuses, where the hand-written parser
/// reads it, a transformation whose parts are in another order than the
/// grammar writes them (derived attributes, refusals, then mappings).
fn out_of_order(e: &tuml::tuml::Error) -> bool {
    e.message == "expected \"Make\", found \"The\""
        || e.message == "expected \"Make\", found \"Refuse\""
}

/// The difference between the two parsers on `text`, if any, and whether
/// it is a known one.
fn compare(text: &str) -> Option<(String, bool)> {
    match (parse(text), read(text)) {
        (Ok(a), Ok(b)) if a == b => None,
        (Ok(a), Ok(b)) => Some((format!("read otherwise:\n{a:?}\n{b:?}"), false)),
        (Err(a), Err(b)) if (a.pos, &a.message) == (b.pos, &b.message) => None,
        (Err(a), Err(b)) => {
            let known = (a.pos == b.pos || a.message.starts_with(DIFFERENT[5].0))
                && DIFFERENT
                    .iter()
                    .any(|(h, c, _)| a.message.starts_with(h) && b.message.starts_with(c));
            Some((format!("errors differ:\n  {a}\n  {b}"), known))
        }
        (Ok(_), Err(e)) => Some((
            format!("refused by the compiled parser only: {e}"),
            out_of_order(&e),
        )),
        (Err(e), Ok(_)) => Some((
            format!("refused by the hand-written parser only: {e}"),
            false,
        )),
    }
}

#[test]
fn the_compiled_parser_reads_every_transformation_as_the_hand_written_one() {
    let corpus = corpus();
    let models = corpus
        .iter()
        .filter(|(at, _)| at.ends_with(".tuml"))
        .count();
    assert!(models >= 8, "{models} transformation files");
    let mut differences = Vec::new();
    let mut known = Vec::new();
    let mut read_ok = 0;
    for (at, text) in &corpus {
        if parse(text).is_ok() {
            read_ok += 1;
        }
        match compare(text) {
            Some((d, true)) => known.push(format!("{at}: {d}")),
            Some((d, false)) => differences.push(format!("{at}: {d}")),
            None => {}
        }
    }
    for (n, text) in ODD.iter().enumerate() {
        match compare(text) {
            Some((d, true)) => known.push(format!("odd {}: {d}", n + 1)),
            Some((d, false)) => differences.push(format!("odd {}: {text:?}: {d}", n + 1)),
            None => {}
        }
    }
    eprintln!(
        "{} transformations ({read_ok} read), {} odd ones; {} known differences:\n{}",
        corpus.len(),
        ODD.len(),
        known.len(),
        known.join("\n")
    );
    assert!(read_ok > 10, "{read_ok} transformations read");
    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// The grammar is read, with its values and conditions left to the
/// transformation parser: `qed grammar
/// model/grammar/transformation.print.ebnf --check --metamodel
/// model/self/transformation.tuml`.
#[test]
fn the_transformation_grammar_checks_for_reading() {
    let text =
        std::fs::read_to_string(format!("{ROOT}/model/grammar/transformation.print.ebnf")).unwrap();
    let g = tuml::grammar::printing::parse_ebnf("transformation.print", &text).unwrap();
    assert_eq!(g.parsed, ["term", "condition", "primary"]);
    assert!(tuml::grammar::reading::is_read(&g));
    assert_eq!(tuml::grammar::reading::check(&g), Vec::<String>::new());
    // Left to the grammar, the values cannot be read: a condition begins
    // with a value whose end only the words after it tell.
    let mut whole = g.clone();
    whole.parsed.clear();
    let found = tuml::grammar::reading::check(&whole);
    assert!(
        found.iter().any(|f| f.starts_with("condition: ")),
        "{found:?}"
    );
    // Printed, the grammar keeps the mark.
    assert!(tuml::grammar::printing::to_ebnf(&g).contains("? parsed term, condition, primary ?"));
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
                let _ = parse(t);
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
