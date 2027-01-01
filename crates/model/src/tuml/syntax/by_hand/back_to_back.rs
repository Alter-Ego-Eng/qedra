//! Patches read by the parser compiled from their printing grammar (step
//! 56b, `generated/self/rust/patch_parser.rs`), back to back with the
//! hand-written reader it replaced (the oracle, [`super`]) on every patch of the repository (its files, the
//! rounds of the sessions, the documentation's examples and the patches
//! written in Rust sources) and on malformed patches:
//! - the patch the model's patching applies is the same, positions
//!   included, so every element is read at the same place;
//! - each declaration, name and item read is the text as written: read
//!   again alone, it is what the hand-written parser read there, and the
//!   patch printed from them reads as the text does;
//! - errors are the same: position, message and what was expected;
//! - recovering, the same errors and the same patch of what was read, and
//!   at the end of every line, the same words tried there (completion).

use std::path::{Path, PathBuf};

use crate::patch_printer::print;
use crate::tuml::lexer;
use crate::tuml::syntax::reading::{self, Read, read, syntax};
use crate::tuml::syntax::{Decl, Op, Patch as Syntax};

use super::read as by_hand;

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

/// The Rust string literals of `text` that hold a patch.
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("Patch for ") {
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
        // A literal that holds only a head (`"Patch for {name}, …"`) is
        // a format, not a patch.
        if !s.contains('{') && s.contains('\n') {
            out.push(s);
        }
    }
    out
}

/// Every patch of the repository, with where it is.
pub fn corpus() -> Vec<(String, String)> {
    let root = Path::new(ROOT);
    let mut out = Vec::new();
    let mut found = Vec::new();
    files(root, "tpatch", &mut found);
    for f in found {
        let text = std::fs::read_to_string(&f).unwrap();
        out.push((f.display().to_string(), text));
    }
    let mut docs = vec![root.join("README.md")];
    files(&root.join("docs"), "md", &mut docs);
    files(&root.join("integrations"), "md", &mut docs);
    for f in docs {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut lines = text.lines().enumerate();
        while let Some((n, line)) = lines.next() {
            if line.trim() != "```tpatch" {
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
            out.push((format!("{}:{}", f.display(), n + 1), block));
        }
    }
    let mut sources = Vec::new();
    files(&root.join("crates"), "rs", &mut sources);
    // This file's own malformed patches are compared below.
    sources.retain(|f| !f.ends_with("by_hand/back_to_back.rs"));
    for f in sources {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, l) in literals(&text).into_iter().enumerate() {
            out.push((format!("{} (literal {})", f.display(), n + 1), l));
        }
    }
    out
}

/// Malformed patches, and patches written otherwise than canonically.
const ODD: &[&str] = &[
    "",
    "Model X, version 1.\n",
    "Patch X, version 1.\n",
    "Patch for x, version 1.\n\nRemove A.\n",
    "Patch for X version 1.\n\nRemove A.\n",
    "Patch for X, version 1.5.\n\nRemove A.\n",
    "Patch for X, version two.\n\nRemove A.\n",
    "Patch for X, version 99999999999999999999.\n\nRemove A.\n",
    "Patch for X, version 1\n\nRemove A.\n",
    "Patch for X, version 1.\n",
    "Patch for X, version 1.\n> Described.\n",
    "Patch for X, version 1.\n\nDelete A.\n",
    "Patch for X, version 1.\n\nAdd\n  A Y has:\n    - a: text\n",
    "Patch for X, version 1.\n\nAdd:\n",
    "Patch for X, version 1.\n\nAdd:\n  A Y has:\n    - a: text\n  junk\n",
    "Patch for X, version 1.\n\nAdd:\n  A Y has:\n    - a: text\n\nRemove A.\nRemove B\n",
    "Patch for X, version 1.\n\nAdd:\n  > A description first.\n  A Y has:\n    - a: text\n",
    "Patch for X, version 1.\n\nAdd:\nA Y has:\n  - a: text\nA Z has:\n  - b: text\n",
    "Patch for X, version 1.\n\nAdd: A Y has: - a: text\nRemove B.\n",
    "Patch for X, version 1.\n\nChange:\n  A Y has:\n    - a: text\n",
    "Patch for X, version 1.\n\nChange:\n  A Y has:\n    - a: text\n\nRemove 5.\n",
    "Patch for X, version 1.\n\nChange:\n  The Courtyard is a Y with:\n    - a: 2\n\n  A Y has:\n    - a: text\n",
    "Patch for X, version 1.\n\nReplace:\n  A Y has:\n    - a:\n",
    "Patch for X, version 1.\n\nRemove operation.\n",
    "Patch for X, version 1.\n\nRemove operation has x.\n",
    "Patch for X, version 1.\n\nRemove operation parse level\n",
    "Patch for X, version 1.\n\nRemove query 5.\n",
    "Patch for X, version 1.\n\nRemove requirement x.\n",
    "Patch for X, version 1.\n\nRemove requirement \"bad name!\".\n",
    "Patch for X, version 1.\n\nRemove scenario x.\n",
    "Patch for X, version 1.\n\nRemove examples.\n",
    "Patch for X, version 1.\n\nRemove examples of \"x\".\n",
    "Patch for X, version 1.\n\nRemove examples of a run.\n",
    "Patch for X, version 1.\n\nRemove examples of a Run.\n",
    "Patch for X, version 1.\n\nRemove examples of fault margin.\n",
    "Patch for X, version 1.\n\nRemove scenario \"Bad name\".\n",
    "Patch for X, version 1.\n\nRemove scenario \"a b\".\n",
    "Patch for X, version 1.\n\nRemove 5.\n",
    "Patch for X, version 1.\n\nRemove A\n",
    "Patch for X, version 1.\n\nRemove a.\n",
    "Patch for X, version 1.\n\nRemove from state X for an Y:\n  - state A\n",
    "Patch for X, version 1.\n\nRemove from state machine L for Order:\n  - state A\n",
    "Patch for X, version 1.\n\nRemove from state machine L for an Order\n  - state A\n",
    "Patch for X, version 1.\n\nRemove from state machine L for an Order:\n  - on x, A goes B\n",
    "Patch for X, version 1.\n\nRemove from state machine L for an Order:\n  - state a\n",
    "Patch for X, version 1.\n\nRemove from Courtyard:\n  - 5\n",
    "Patch for X, version 1.\n\nRemove from Courtyard:\n  - house\n  - the parcel\n",
    "Patch for X, version 1.\n\nRemove from an Order:\n",
    "Patch for X, version 1.\n\nRemove from an Order:\nRemove B.\n",
    "Patch for X, version 1.\n\nRemove from 5:\n  - a\n",
    "Patch for X, version 1.\n\nRemove from an Order:\n  - Rule x\n",
    "Patch for X, version 1.\n\nRemove from an Order:\n  - Preference 5\n",
    "Patch for X, version 1.\n\nRemove from an Order:\n  - State machine L\n  - the total\n  - Rule \"r\"\n  - Paid\n  - note\n",
    "Patch for X, version 1.\n\nUse .\n",
    "Patch for X, version 1.\n\nUse A, b.\n",
    "Patch for X, version 1.\n\nUse A and.\n",
    "Patch for X, version 1.\n\nUse A B.\n",
    "Patch for X, version 1.\n\nUse A, B, C.\n",
    "Patch for X, version 1.\n\nUse A and B and C.\n",
    "Patch for X, version 1.\n\nUse A and B, C.\n",
    "Patch for X, version 1.\n\nUse A\n",
    "Patch for X, version 1.\n\nMove A to.\n",
    "Patch for X, version 1.\n\nMove A, B to C.\n> The new model.\n",
    "Patch for X, version 1.\n\nMove a to B.\n",
    "Patch for X, version 1.\n\nMove A B to C.\n",
    "Patch for X, version 1.\n\nMove A to B\n",
    "Patch for X, version 1.\n\nMove A and B and C to D.\n",
    "Patch for X, version 1.\n\n**Add:**\n  A Y has:\n    - a: text\n",
    "Patch for X, version 1.\n\nAdd:\n  A Y has:\n    - a: text\n\n\n\n  A Z has:\n\n    - b: text\n\nRemove Q.\n",
    "Patch for X, version 1.\n\nRemove B\nChange:\n  The C is a Y with:\n    - a: 2\n\nUse Q.\nRemove\n",
    "Patch for X, version 1.\n\nAdd:\n  A Y has:\n    - a text\n    - b: text\n\nUse q.\nMove A to B.\n",
];

/// The debug text of `x` without positions, to compare what was read
/// at two places.
fn unplaced(x: &impl std::fmt::Debug) -> String {
    let s = format!("{x:?}");
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("Pos { line: ") {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('}').unwrap();
        out.push_str("Pos");
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

/// A declaration read again alone, in a patch of its own.
fn alone(text: &str) -> Result<Decl, String> {
    let body: Vec<String> = text
        .lines()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("  {l}")
            }
        })
        .collect();
    let patch = format!("Patch for X, version 1.\n\nAdd:\n{}\n", body.join("\n"));
    match by_hand(&patch).map_err(|e| e.to_string())?.ops.pop() {
        Some(Op::Add(mut d)) if d.len() == 1 => Ok(d.pop().unwrap()),
        other => Err(format!("read alone as {other:?}")),
    }
}

/// The differences between the two parsers on `text`.
fn compare(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    // Read without the texts, as the model's patching reads it.
    match (by_hand(text), syntax(text)) {
        (Ok(a), Ok(b)) if a == b => {}
        (Err(a), Err(b))
            if (a.pos, &a.message, &a.expected) == (b.pos, &b.message, &b.expected) => {}
        (a, b) => out.push(format!("read otherwise without texts:\n{a:?}\n{b:?}")),
    }
    match (by_hand(text), read(text)) {
        (Ok(hand), Ok(Read { patch, syntax, .. })) => {
            if hand != syntax {
                out.push(format!("read otherwise:\n{hand:?}\n{syntax:?}"));
                return out;
            }
            out.extend(texts(&hand, &patch.operations));
            match print(&patch).map(|t| by_hand(&t)) {
                Some(Ok(again)) if unplaced(&again) == unplaced(&hand) => {}
                Some(Ok(again)) => out.push(format!("printed, reads otherwise: {again:?}")),
                Some(Err(e)) => out.push(format!("printed, does not read: {e}")),
                None => out.push("does not print".into()),
            }
        }
        (Err(a), Err(b)) => {
            if (a.pos, &a.message) != (b.pos, &b.message) {
                out.push(format!("errors differ:\n  {a}\n  {b}"));
            } else if a.expected != b.expected {
                out.push(format!(
                    "{a}: expected differ:\n  {:?}\n  {:?}",
                    a.expected, b.expected
                ));
            }
        }
        (Ok(_), Err(e)) => out.push(format!("refused by the compiled parser only: {e}")),
        (Err(e), Ok(_)) => out.push(format!("refused by the hand-written parser only: {e}")),
    }
    out.extend(recovering(text));
    out
}

/// The differences between the two parsers recovering after errors, and
/// in what they tried at the end of each line.
fn recovering(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(tokens) = lexer::tokenize_in(text, true) else {
        return out;
    };
    let a = format!("{:?}", super::parse_recovering(&tokens));
    let b = format!("{:?}", reading::parse_recovering(&tokens));
    if a != b {
        out.push(format!("recover otherwise:\n{a}\n{b}"));
    }
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        end += line.len();
        let at = text[..end].trim_end_matches('\n');
        let Ok(tokens) = lexer::tokenize_in(at, true) else {
            continue;
        };
        let (a, b) = (
            super::expected_at_end(&tokens),
            reading::expected_at_end(&tokens),
        );
        if a != b {
            out.push(format!("at {at:?}, tried otherwise:\n{a:?}\n{b:?}"));
        }
    }
    out
}

/// Each declaration read as written: read again alone, it is the same.
fn texts(hand: &Syntax, ops: &[crate::patches::Operation]) -> Vec<String> {
    use crate::patches::Operation as O;
    let mut out = Vec::new();
    for (op, written) in hand.ops.iter().zip(ops) {
        let (Op::Add(d) | Op::Replace(d) | Op::Change(d)) = op else {
            continue;
        };
        let (O::Addition { declarations }
        | O::Replacement { declarations }
        | O::Change { declarations }) = written
        else {
            out.push(format!("another operation: {written:?}"));
            continue;
        };
        for (decl, text) in d.iter().zip(declarations) {
            match alone(text) {
                Ok(again) if unplaced(&again) == unplaced(decl) => {}
                Ok(again) => out.push(format!("{text:?} reads alone as {again:?}")),
                Err(e) => out.push(format!("{text:?} does not read alone: {e}")),
            }
        }
    }
    out
}

#[test]
fn the_compiled_parser_reads_every_patch_as_the_hand_written_one() {
    let corpus = corpus();
    assert!(corpus.len() > 120, "{} patches", corpus.len());
    let mut differences = Vec::new();
    let mut read_ok = 0;
    for (at, text) in &corpus {
        if by_hand(text).is_ok() {
            read_ok += 1;
        }
        for d in compare(text) {
            differences.push(format!("{at}: {d}"));
        }
    }
    for (n, text) in ODD.iter().enumerate() {
        for d in compare(text) {
            differences.push(format!("odd patch {}: {text:?}: {d}", n + 1));
        }
    }
    eprintln!(
        "{} patches, {read_ok} read, {} odd ones",
        corpus.len(),
        ODD.len()
    );
    assert!(read_ok > 100, "{read_ok} patches read");
    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

#[test]
fn a_declaration_is_its_text_as_written() {
    let text = "Patch for Shop, version 2.\n> Refunds.\n\nAdd:\n  An Order has:\n  > Kept.\n    - refunded: decimal\n\n  A Status is one of: Open, Closed.\n\nRemove from state machine Lifecycle for an Order:\n  - on cancel, Placed becomes Cancelled\n\nRemove requirement \"never overdose\".\n\nUse House, Money and Payments.\n";
    let r = read(text).unwrap();
    assert_eq!(r.patch.model, "Shop");
    assert_eq!(r.patch.description.as_deref(), Some("Refunds."));
    use crate::patches::Operation as O;
    assert_eq!(
        r.patch.operations,
        vec![
            O::Addition {
                declarations: vec![
                    "An Order has:\n> Kept.\n  - refunded: decimal".into(),
                    "A Status is one of: Open, Closed.".into(),
                ],
            },
            O::RemovalOfItems {
                target: "state machine Lifecycle for an Order".into(),
                items: vec!["on cancel, Placed becomes Cancelled".into()],
            },
            O::Removal {
                what: Some("requirement".into()),
                name: "\"never overdose\"".into(),
            },
            O::Use {
                models: vec!["House".into(), "Money".into(), "Payments".into()],
            },
        ]
    );
    assert_eq!(print(&r.patch).as_deref(), Some(text));
    // Each class of words read, where it starts and where the next word
    // starts.
    let first = &r.spans[0];
    assert_eq!(
        (first.class, first.start.line, first.start.column),
        ("TUML_MODEL", 1, 11)
    );
    let decl = r
        .spans
        .iter()
        .find(|s| s.class == "TUML_DECLARATION")
        .unwrap();
    assert_eq!((decl.start.line, decl.start.column), (5, 3));
    assert_eq!((decl.end.line, decl.end.column), (9, 3));
}

/// The grammar maps to the Patches metamodel, and is read: `qed grammar
/// model/grammar/patch.print.ebnf --check --metamodel model/self/patches.tuml`.
#[test]
fn the_patch_grammar_checks_for_printing_and_reading() {
    let text = std::fs::read_to_string(format!("{ROOT}/model/grammar/patch.print.ebnf")).unwrap();
    let g = crate::grammar::printing::parse_ebnf("patch.print", &text).unwrap();
    let m = crate::tuml::parse(
        &std::fs::read_to_string(format!("{ROOT}/model/self/patches.tuml")).unwrap(),
    )
    .unwrap();
    let errors: Vec<String> = crate::grammar::mapping::check(&g, &m)
        .into_iter()
        .filter(|f| f.error)
        .map(|f| format!("{}: {}", f.rule, f.message))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    // A choice the next two words do not decide is refused.
    let worse = text.replace(
        "\"Remove\" \"from\" items_removed",
        "\"Remove\" items_removed",
    );
    let g = crate::grammar::printing::parse_ebnf("patch.print", &worse).unwrap();
    assert!(
        crate::grammar::mapping::check(&g, &m)
            .iter()
            .any(|f| f.error && f.message.starts_with("read: ")),
    );
}

/// Work to compare the parsers by (instructions, not wall-clock time:
/// `valgrind --tool=callgrind` on `timing::by_hand` and
/// `timing::compiled_without_texts` in the library's tests, built with
/// `--release`, each reading every patch of the repository ten times,
/// less `timing::baseline`).
mod timing {
    use super::*;

    fn texts() -> Vec<String> {
        corpus().into_iter().map(|(_, t)| t).collect()
    }

    /// What both pay: finding and reading the files.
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
                let _ = super::by_hand(t);
            }
        }
    }

    #[test]
    #[ignore]
    fn compiled_without_texts() {
        let texts = texts();
        for _ in 0..10 {
            for t in &texts {
                let _ = super::syntax(t);
            }
        }
    }

    #[test]
    #[ignore]
    fn compiled() {
        let texts = texts();
        for _ in 0..10 {
            for t in &texts {
                let _ = super::read(t);
            }
        }
    }
}
