//! The requirements of qed's own models are cited by the proofs and tests that
//! give evidence for them.

use std::collections::BTreeSet;
use std::path::Path;

/// qed's own requirements (step 27): every software requirement of the
/// self models is cited by a proof or a test that gives evidence for it,
/// and every requirement cited exists.
#[test]
fn every_requirement_of_qed_has_evidence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut written = BTreeSet::new();
    for e in std::fs::read_dir(root.join("model/self")).unwrap() {
        let text = std::fs::read_to_string(e.unwrap().path()).unwrap();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Requirement \"QED-") {
                let label = rest.split('"').next().unwrap();
                written.insert(format!("QED-{label}"));
            }
        }
    }
    let mut sources = Vec::new();
    for dir in [
        "lean/Qed",
        "lean/Qed/Gate",
        "lean/Qed/Gate/Expressions",
        "crates/model/tests",
    ] {
        for e in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "lean" || x == "rs") {
                // Comments break lines: read a label across a line break.
                let text = std::fs::read_to_string(&p).unwrap();
                let joined: Vec<&str> = text
                    .split_whitespace()
                    .filter(|w| !matches!(*w, "///" | "//" | "--" | "/-" | "-/"))
                    .collect();
                sources.push(joined.join(" "));
            }
        }
    }
    let all = sources.join("\n");
    for label in written.iter().filter(|l| l.starts_with("QED-SRS-")) {
        assert!(
            all.contains(label.as_str()),
            "{label}: no proof or test cites it"
        );
    }
    // A citation is a label: the prefix and a number.
    let mut cited = 0;
    for (i, _) in all.match_indices("QED-SRS-") {
        let rest = &all[i..];
        if !rest["QED-SRS-".len()..].starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        assert!(
            written.iter().any(|w| rest.starts_with(w.as_str())),
            "a citation of a requirement that is not written: {}",
            &rest[..rest.len().min(60)]
        );
        cited += 1;
    }
    assert!(cited >= 5, "{cited} citations");
}
