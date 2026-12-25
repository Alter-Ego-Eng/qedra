//! Free text of a model is data in every target (roadmap step 58d): each
//! generator runs on a harmless and on a hostile version of the same model,
//! whose descriptions and quoted texts try to end the comment or the string
//! they are written in. With comments and strings taken out, the generated
//! code must be the same: nothing of the text became code.
//!
//! Python has its own tests, which read it with Python's parser
//! (`crates/cartridges/python-*/tests/hostile.rs`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What ends a comment, a string, a raw string or a statement somewhere.
const TEXT: &str = r###"PWN */ PWN -/ PWN ' ; PWN "; PWN "#; PWN "##; PWN """ PWN ''; -- PWN // PWN # PWN $(PWN) `PWN` {PWN} ${PWN} %s <PWN> \ PWN \"###;

/// Texts in quotes where a service's model may hold them.
const QUOTED: &str = r#"Model Quoted, version 1.

A Tag is text written as "TEXT" then 1 to 3 digits.
> TEXT

A Box has:
> TEXT
  - code: identifier
  - label: text of at most 400 characters, initially "TEXT"
    > TEXT
  - tag: text of at most 400 characters written as a Tag
  - size: integer from 0 to 9, initially 0

Rule "label is not the forbidden one" for a Box:
  the label is not equal to "OTHER".
> TEXT

Query odd boxes with least (integer from 0 to 9):
  each Box such that the size is at least the least and the label is equal to "TEXT".
> TEXT
"#;

/// The text with its letters and spaces kept, and everything else a letter.
fn harmless(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c
            } else {
                'x'
            }
        })
        .collect()
}

fn in_quotes(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The model with each run of description lines made this text.
fn described(model: &str, text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_description = false;
    for line in model.lines() {
        let bare = line.trim_start();
        if !bare.starts_with('>') {
            in_description = false;
            out.push(line.to_string());
        } else if !in_description {
            in_description = true;
            out.push(format!("{}> {text}", &line[..line.len() - bare.len()]));
        }
    }
    out.join("\n") + "\n"
}

/// The code of a file: without its comments, its strings' contents, white
/// space and last commas. `None` for a language it does not know.
fn code(name: &str, text: &str) -> Option<String> {
    let ext = name.rsplit('.').next().unwrap_or(name);
    let (line, block, quotes): (&[&str], bool, &[char]) = match ext {
        "rs" | "c" | "h" | "sv" | "wit" => (&["//"], true, &['"']),
        "sql" => (&["--"], true, &['\'', '"']),
        "toml" | "yaml" | "yml" | "sh" => (&["#"], false, &['"', '\'']),
        _ => return None,
    };
    let s: Vec<char> = text.chars().collect();
    let at = |i: usize, w: &str| w.chars().enumerate().all(|(k, c)| s.get(i + k) == Some(&c));
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if line.iter().any(|w| at(i, w)) {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
        } else if block && at(i, "/*") {
            i += 2;
            while i < s.len() && !at(i, "*/") {
                i += 1;
            }
            i += 2;
        } else if ext == "rs" && s[i] == 'r' && matches!(s.get(i + 1), Some('"' | '#')) {
            let hashes = s[i + 1..].iter().take_while(|&&c| c == '#').count();
            if s.get(i + 1 + hashes) != Some(&'"') {
                out.push(s[i]);
                i += 1;
                continue;
            }
            let end = format!("\"{}", "#".repeat(hashes));
            i += 2 + hashes;
            while i < s.len() && !at(i, &end) {
                i += 1;
            }
            i += end.len();
            out.push_str("\"\"");
        } else if ext == "rs" && s[i] == '\'' && s.get(i + 2) == Some(&'\'') {
            // A character, `'"'`: not a quote.
            i += 3;
        } else if quotes.contains(&s[i]) {
            let q = s[i];
            i += 1;
            while i < s.len() {
                // A quote of the text: `\"`, or doubled in SQL.
                let escaped = if ext == "sql" {
                    s[i] == q && s.get(i + 1) == Some(&q)
                } else {
                    s[i] == '\\'
                };
                if escaped {
                    i += 2;
                } else if s[i] == q {
                    break;
                } else {
                    i += 1;
                }
            }
            i += 1;
            out.push_str("\"\"");
        } else {
            if !s[i].is_whitespace() {
                out.push(s[i]);
            }
            i += 1;
        }
    }
    Some(out.replace(",)", ")").replace(",}", "}").replace(",]", "]"))
}

fn files(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, base, out);
        } else {
            let name = p.strip_prefix(base).unwrap().display().to_string();
            out.insert(name, std::fs::read_to_string(&p).unwrap());
        }
    }
}

fn generated(dir: &Path, profile: &str, model: &str, version: &str) -> BTreeMap<String, String> {
    let file = dir.join(format!("{version}.tuml"));
    std::fs::write(&file, model).unwrap();
    let to: PathBuf = dir.join(format!("{version}-{profile}"));
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .current_dir(ROOT)
        .args(["gen", profile, "--model"])
        .arg(&file)
        .arg("--out")
        .arg(&to)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{version} {profile}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut all = BTreeMap::new();
    files(&to, &to, &mut all);
    all
}

#[test]
fn no_text_of_a_model_becomes_code() {
    if !Path::new(ROOT)
        .join("lean/.lake/build/bin/qed-check")
        .exists()
    {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let read = |p: &str| std::fs::read_to_string(format!("{ROOT}/model/domain/{p}.tuml")).unwrap();
    let texts = [TEXT.to_string(), harmless(TEXT)];
    let mut cases = vec![(
        "quoted",
        texts.clone().map(|t| {
            let q = QUOTED.replace("\"TEXT\"", &format!("\"{}\"", in_quotes(&t)));
            // Another text than the initial one, which the rule refuses.
            let q = q.replace("OTHER", &in_quotes(&format!("Not {t}")));
            q.replace("TEXT", &t)
        }),
        &["local", "cloud"][..],
    )];
    for (name, profiles) in [
        ("shop", &["local", "cloud"][..]),
        ("pump", &["embedded", "hardware", "wasm"][..]),
        ("sampler", &["embedded", "hardware", "wasm"][..]),
    ] {
        let model = read(name);
        cases.push((name, texts.clone().map(|t| described(&model, &t)), profiles));
    }
    let dir = std::env::temp_dir().join(format!("qed-hostile-{}", std::process::id()));
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    for (name, [hostile, harmless], profiles) in &cases {
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for profile in *profiles {
            let bad = generated(&dir, profile, hostile, "hostile");
            let good = generated(&dir, profile, harmless, "harmless");
            assert_eq!(
                bad.keys().collect::<Vec<_>>(),
                good.keys().collect::<Vec<_>>()
            );
            for (file, text) in &bad {
                let Some(code_of) = code(file, text) else {
                    assert_eq!(text, &good[file], "{name} {profile} {file}: not known here");
                    continue;
                };
                let ext = file.rsplit('.').next().unwrap().to_string();
                *held.entry(ext).or_default() += text.matches("PWN").count();
                assert!(!code_of.contains("PWN"), "{name} {profile} {file}:\n{text}");
                assert_eq!(
                    Some(code_of),
                    code(file, &good[file]),
                    "{name} {profile} {file}"
                );
            }
        }
    }
    // The text is there, or the test tests nothing.
    for ext in ["rs", "h", "sv", "sql", "wit"] {
        assert!(held.get(ext).is_some_and(|&n| n > 0), "{ext}: {held:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
