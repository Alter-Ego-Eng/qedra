//! Back to back (step 54d): the header and the source the transformation
//! `model/transformations/c-embedded.tuml` makes are, byte for byte, those
//! the hand-written printer it replaced wrote. That printer was compared
//! with the transformation on every model of the repository and of the
//! documentation, and on every model the workspace's tests generate, then
//! retired on 2026-12-25; what it wrote is recorded in `back_to_back.txt`,
//! one line a model: a digest of the model's text, of the header and of
//! the source, then where the model was.
//!
//! A model whose text changed since has no record and is not compared;
//! the committed outputs of `generated/embedded/` and the C compiled by
//! the other tests check it. A change meant to change the C is recorded
//! again with `QED_BLESS=1`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_c_embedded::CEmbedded;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

const RECORD: &str = "crates/cartridges/c-embedded/tests/back_to_back.txt";

/// FNV-1a, 64 bits: enough to tell two texts apart, and the same on every
/// platform.
fn digest(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// Every model of the repository and every ```tuml example of the
/// documentation, with where it is.
fn models() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["model/domain", "model/fixtures", "model/sessions"] {
        walk(&root().join(dir), "tuml", &mut files);
    }
    let mut docs = vec![root().join("README.md")];
    walk(&root().join("docs"), "md", &mut docs);
    files.sort();
    docs.sort();
    let relative = |p: &Path| p.strip_prefix(root()).unwrap_or(p).display().to_string();
    let mut out: Vec<(String, String)> = files
        .iter()
        .map(|p| (relative(p), std::fs::read_to_string(p).unwrap()))
        .collect();
    for d in &docs {
        let text = std::fs::read_to_string(d).unwrap();
        let mut block: Option<String> = None;
        for line in text.lines() {
            match &mut block {
                None if line.trim() == "```tuml" => block = Some(String::new()),
                Some(b) if line.trim() == "```" => {
                    out.push((relative(d), std::mem::take(b)));
                    block = None;
                }
                Some(b) => {
                    b.push_str(line);
                    b.push('\n');
                }
                None => {}
            }
        }
    }
    out
}

/// The header and the source of a model, when the cartridge accepts it.
fn generate(text: &str) -> Option<(String, String)> {
    let model = qed_model::tuml::parse(text).ok()?;
    let mut out = Emitter::default();
    CEmbedded
        .generate(
            &Input {
                used: &[],
                model: &model,
                profile: "embedded",
                platform: None,
                cartridges: &["c-embedded".to_string()],
                settings: None,
            },
            &mut out,
        )
        .ok()?;
    let files = out.files();
    let header = files.iter().find(|(n, _)| n.ends_with(".h"))?.1.clone();
    let source = files.iter().find(|(n, _)| n.ends_with(".c"))?.1.clone();
    Some((header, source))
}

#[test]
fn the_transformation_writes_what_the_retired_printer_wrote() {
    let path = root().join(RECORD);
    if std::env::var_os("QED_BLESS").is_some() {
        let mut lines = BTreeMap::new();
        for (at, text) in models() {
            if let Some((header, source)) = generate(&text) {
                lines.entry(digest(&text)).or_insert(format!(
                    "{} {} {at}",
                    digest(&header),
                    digest(&source)
                ));
            }
        }
        let record: String = lines
            .into_iter()
            .map(|(model, rest)| format!("{model} {rest}\n"))
            .collect();
        std::fs::write(&path, record).unwrap();
        return;
    }
    let record: BTreeMap<String, (String, String)> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| {
            let mut w = l.split(' ');
            let model = w.next().unwrap().to_string();
            let header = w.next().unwrap().to_string();
            let source = w.next().unwrap().to_string();
            (model, (header, source))
        })
        .collect();
    let mut compared = 0;
    for (at, text) in models() {
        let Some((header, source)) = record.get(&digest(&text)) else {
            continue;
        };
        let (h, c) = generate(&text).unwrap_or_else(|| panic!("{at}: no longer generates"));
        assert_eq!(
            &digest(&h),
            header,
            "{at}: the header differs from the record"
        );
        assert_eq!(
            &digest(&c),
            source,
            "{at}: the source differs from the record"
        );
        compared += 1;
    }
    assert!(compared >= 40, "only {compared} models compared");
}
