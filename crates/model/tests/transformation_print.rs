//! Transformations printed from their printing grammar (step 56a):
//! `model/grammar/transformation.print.ebnf`, interpreted and compiled to
//! Rust (`tuml::transformation_printer`, qed's printer since the
//! hand-written one was deleted), writes every transformation of the
//! repository and of the documentation as it is written.

use tuml::grammar::{printing::parse_ebnf, unparse::print};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The transformations of `model/transformations/` and the documentation's
/// examples, with where they are.
fn corpus() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(format!("{ROOT}/model/transformations"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for f in files {
        out.push((
            f.display().to_string(),
            std::fs::read_to_string(&f).unwrap(),
        ));
    }
    let mut docs = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(format!("{ROOT}/docs"))];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                docs.push(p);
            }
        }
    }
    docs.sort();
    for p in docs {
        let text = std::fs::read_to_string(&p).unwrap();
        let mut block: Option<String> = None;
        for line in text.lines() {
            match &mut block {
                None if line.trim_end() == "```tuml" => block = Some(String::new()),
                Some(b) if line.trim_end() == "```" => {
                    if tuml::tuml::transformation::is_transformation(b) {
                        out.push((p.display().to_string(), b.clone()));
                    }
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

#[test]
fn transformations_are_printed_from_their_grammar() {
    let file = format!("{ROOT}/model/grammar/transformation.print.ebnf");
    let g = parse_ebnf("transformation", &std::fs::read_to_string(&file).unwrap()).unwrap();
    let corpus = corpus();
    let mut wrong = Vec::new();
    for (at, text) in &corpus {
        let t = tuml::tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{at}: {e}"));
        // The files and the documentation are canonical: printed as written.
        let expected = text.clone();
        let value: serde_json::Value =
            serde_json::from_str(&tuml::canonical::to_string(&t).unwrap()).unwrap();
        match print(&g, "transformation", &value) {
            Ok(printed) if printed == expected => {}
            Ok(printed) => {
                let line = expected
                    .lines()
                    .zip(printed.lines())
                    .find(|(a, b)| a != b)
                    .map_or_else(
                        || {
                            let (a, b) = (expected.lines().count(), printed.lines().count());
                            let more = if a > b { &expected } else { &printed };
                            let extra: Vec<&str> = more.lines().skip(a.min(b)).take(3).collect();
                            format!("expected {a} lines, printed {b}; then {extra:?}")
                        },
                        |(a, b)| format!("\n  expected {a}\n  printed  {b}"),
                    );
                wrong.push(format!("{at}: {line}"));
            }
            Err(e) => wrong.push(format!("{at}: {e}")),
        }
        // The same grammar compiled to Rust by the self cartridge.
        match tuml::transformation_printer::print(&t) {
            Some(printed) if printed == expected => {}
            Some(_) => wrong.push(format!("{at}: compiled: not as written")),
            None => wrong.push(format!("{at}: compiled: not printed")),
        }
    }
    assert!(
        corpus.len() >= 9,
        "expected transformations, found {}",
        corpus.len()
    );
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        corpus.len(),
        wrong.join("\n")
    );
}

/// What does not print, part by part: the first item of each mapping that
/// fails, for finding a rule that does not fit.
#[test]
#[ignore = "a diagnostic: cargo test -- --ignored --nocapture"]
fn parts_that_do_not_print() {
    let file = format!("{ROOT}/model/grammar/transformation.print.ebnf");
    let g = parse_ebnf("transformation", &std::fs::read_to_string(&file).unwrap()).unwrap();
    for (at, text) in corpus() {
        let t = tuml::tuml::transformation::parse(&text).unwrap();
        let value: serde_json::Value =
            serde_json::from_str(&tuml::canonical::to_string(&t).unwrap()).unwrap();
        for m in value["mappings"].as_array().unwrap() {
            if print(&g, "mapping", m).is_err() {
                for i in m["items"].as_array().unwrap() {
                    if let Err(e) = print(&g, "term", &i["value"]) {
                        println!("{at}: item {}: {e}\n  {}", i["field"], i["value"]);
                        // The parts of a join, each alone.
                        for p in i["value"]["Join"]["parts"].as_array().into_iter().flatten() {
                            for rule in ["join_part", "join_end", "term"] {
                                if let Err(e) = print(&g, rule, p) {
                                    println!("    {rule}: {e}: {p}");
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    }
}
