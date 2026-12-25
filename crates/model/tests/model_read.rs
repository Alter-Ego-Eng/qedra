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

use tuml::tuml::Error;
use tuml::tuml::syntax::model_reading::{
    read, read_by_hand, read_by_hand_recovering, read_recovering, resolve,
};
use tuml::tuml::target::is_target;
use tuml::tuml::transformation::is_transformation;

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

/// An error as both parsers are compared on: where, what, and what the
/// grammar allows there.
fn said(e: &Error) -> String {
    format!(
        "{}:{} {} {:?}",
        e.pos.line, e.pos.column, e.message, e.expected
    )
}

#[test]
fn every_model_is_read_the_same() {
    let corpus = corpus();
    assert!(corpus.len() > 300, "{} models", corpus.len());
    let mut resolved = 0;
    for (at, text) in &corpus {
        let hand = read_by_hand(text);
        let compiled = read(text);
        match (&hand, &compiled) {
            (Ok(h), Ok(c)) => {
                assert!(h == c, "{at}: the two parsers read different models");
                if let (Ok(a), Ok(b)) = (resolve(h), resolve(c)) {
                    assert_eq!(a, b, "{at}");
                    resolved += 1;
                }
            }
            (Err(h), Err(c)) => assert_eq!(said(h), said(c), "{at}"),
            _ => panic!(
                "{at}: by hand {:?}, compiled {:?}",
                hand.as_ref().err().map(said),
                compiled.as_ref().err().map(said)
            ),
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
    // Several errors, each in its declaration.
    "Model M, version 1.\nA Pump has:\n  - rate integer\nA Valve has:\n  - Flow: integer\nThe double of a Pump is.\nA Tank has:\n  - level: integer\n",
];

/// The malformed models the two parsers say different things about, and
/// why. Each is the compiled parser following the grammar, where the
/// hand-written one had words of its own.
const DIFFERENT: &[(&str, &str)] = &[
    // The same errors; the hand-written parser recovers after an error in
    // an attribute and keeps the class, the compiled one recovers after
    // the declaration, as after any error.
    (
        "Model M, version 1.\nA Pump has:\n  - Rate: integer\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate: integr\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - the rate: integer\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate, also called: integer\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate, called speed: integer\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate: integer from 0 to 9, 3\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate followed by: integer\n",
        "recovers after the declaration, not the attribute",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate integer\nA Valve has:\n  - Flow: integer\nThe double of a Pump is.\nA Tank has:\n  - level: integer\n",
        "recovers after the declaration, so the next one, where the error is, is skipped",
    ),
    (
        "Model M, version 1.\nA Pump has:\n  - rate: integer\nRule \"positive\" a Pump:\n  the rate is at least 0.\n",
        "the hand-written parser reads on as if `for` were there; the compiled one recovers after the declaration",
    ),
    // Messages: the compiled parser says what the grammar's choices begin
    // with; the hand-written one has words of its own.
    (
        "Model M, version 1.\nA Pump has\n  - rate: integer\n",
        "`\":\" or \"no\"`, both of the grammar's choices, where the hand-written parser names one",
    ),
    (
        "Model M, version 1.\nA Pump, also called Engine, is one of: A, B.\n",
        "the phrases of a class's kind, where the hand-written parser says an enumeration has no other names",
    ),
    (
        "Model M, version 1.\nOperation double with x (integer) gives integer, decreasing the x.\n",
        "`expected \":\"`, without the hand-written parser's reason (only an operation with a body has a measure)",
    ),
    (
        "Model M, version 1.\nA Room has:\n  - area: integer\nThe Room Den\n",
        "`\"has:\" or \".\"`, both of the grammar's choices, where the hand-written parser names one",
    ),
    (
        "Model M, version 1.\nOperation double for Pump gives integer.\n",
        "the same message; tried there: `for`, the grammar's word, where the hand-written parser tried `a` and `an`",
    ),
    // Where a name ends: the grammar's follow is `of` and an article.
    (
        "Model M, version 1.\nA Pump has:\n  - rate: integer\nThe double of Pump is the rate.\n",
        "the name ends before `of` and an article, so `of` is read in it and `of` is expected at `Pump`; the hand-written parser ends it at any `of`",
    ),
];

#[test]
fn malformed_models_are_refused_alike() {
    let mut different = Vec::new();
    for text in MALFORMED {
        let hand = read_by_hand(text);
        let compiled = read(text);
        let (h, c) = (
            hand.as_ref().err().map(said),
            compiled.as_ref().err().map(said),
        );
        let (hr, cr) = (read_by_hand_recovering(text), read_recovering(text));
        let recovered =
            |r: &(Option<_>, Vec<Error>)| -> Vec<String> { r.1.iter().map(said).collect() };
        let same = hand == compiled && hr.0 == cr.0 && recovered(&hr) == recovered(&cr);
        if !same {
            different.push(format!(
                "{text:?}\n  by hand:  {h:?} {:?}\n  compiled: {c:?} {:?}",
                recovered(&hr),
                recovered(&cr)
            ));
        }
    }
    let known: Vec<&str> = DIFFERENT.iter().map(|d| d.0).collect();
    let unknown: Vec<&String> = different
        .iter()
        .filter(|d| !known.iter().any(|k| d.starts_with(&format!("{k:?}"))))
        .collect();
    assert!(
        unknown.is_empty(),
        "{} differences not listed:\n{}",
        unknown.len(),
        unknown
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    for (k, _) in DIFFERENT {
        assert!(
            different.iter().any(|d| d.starts_with(&format!("{k:?}"))),
            "{k:?} is read alike now: remove it from DIFFERENT"
        );
    }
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
                let _ = read_by_hand(t);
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
