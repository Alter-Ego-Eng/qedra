//! A patch as data (step 63a): every patch of the repository goes to JSON
//! and back to the same patch, a problem's place in the text is found in the
//! JSON, and what is no patch is refused with where and why.

use std::path::{Path, PathBuf};

use tuml::grammar::json_schema;
use tuml::patches::{Operation, Patch};
use tuml::tuml::syntax::reading::{Read, read};
use tuml::tuml::{Pos, patch_json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn patches(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    all.sort_by_key(std::fs::DirEntry::path);
    for f in all {
        let path = f.path();
        if path.is_dir() {
            patches(&path, out);
        } else if path.extension().is_some_and(|e| e == "tpatch") {
            out.push(path);
        }
    }
}

/// The patches of the repository that read, with their files.
fn all() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["model", "docs", "bench"] {
        patches(&Path::new(ROOT).join(dir), &mut files);
    }
    let texts = files
        .into_iter()
        .map(|f| (f.display().to_string(), std::fs::read_to_string(f).unwrap()));
    // Some sessions begin with a patch that does not read.
    let all: Vec<_> = texts.filter(|(_, t)| read(t).is_ok()).collect();
    assert!(all.len() > 150, "{} patches", all.len());
    all
}

fn at(read: &Read, i: usize) -> Pos {
    read.spans[i].start
}

#[test]
fn every_patch_of_the_repository_is_the_same_after_json() {
    for (file, text) in all() {
        let json = patch_json::to_json(&text).unwrap();
        let back = patch_json::read(&json).unwrap_or_else(|e| panic!("{file}: {e}"));
        let (a, b) = (read(&text).unwrap(), read(&back.text).unwrap());
        assert_eq!(a.patch, b.patch, "{file}");
        // In one line too, as services write it.
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let line = patch_json::read(&value.to_string()).unwrap();
        assert_eq!(line.text, back.text, "{file}");
    }
}

/// The reader says where each part of the text begins; `Places` must find
/// the string of the JSON it came from, at its first character.
#[test]
fn a_place_in_the_text_is_found_in_the_json() {
    let mut seen = 0;
    for (file, text) in all() {
        let json = patch_json::to_json(&text).unwrap();
        let written = patch_json::read(&json).unwrap();
        let places = written.places.unwrap();
        let read = read(&written.text).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        for (i, span) in read.spans.iter().enumerate() {
            let listed = ["TUML_DECLARATION", "ITEM", "TUML_SLOT"];
            if !listed.iter().any(|l| span.class.ends_with(l)) {
                continue;
            }
            let start = at(&read, i);
            let (pointer, line, column) = places.at(start.line, start.column);
            assert_eq!((line, column), (1, 1), "{file}: {pointer} {start:?}");
            let string = value.pointer(pointer).and_then(|v| v.as_str());
            let string = string.unwrap_or_else(|| panic!("{file}: no text at {pointer}"));
            let line = written.text.lines().nth(start.line as usize - 1).unwrap();
            assert!(line.ends_with(string.lines().next().unwrap()), "{file}");
            // Its last line is in it too.
            let more = string.lines().count() as u32 - 1;
            let last = places.at(start.line + more, 1);
            assert_eq!((last.0, last.1), (pointer, more + 1), "{file}");
            seen += 1;
        }
    }
    assert!(seen > 500, "{seen} parts");
}

fn answer(operations: &str) -> String {
    format!(
        "{{\"refusal\": null, \"patch\": {{\"model\": \"Shop\", \"version\": 1, \"description\": null, \"operations\": [{operations}]}}}}"
    )
}

#[test]
fn what_is_no_patch_is_refused_with_where_and_why() {
    let refused = |json: &str| patch_json::read(json).unwrap_err();
    for (json, why) in [
        (answer(""), "/patch/operations: a patch has an operation"),
        (
            answer(r#"{"Add": {"declarations": ["A Box has:"]}}"#),
            "unknown variant `Add`, expected one of `Addition`",
        ),
        (
            answer(r#"{"Addition": {"declarations": []}}"#),
            "/patch/operations/0/Addition: a list is empty",
        ),
        (
            answer(r#"{"Removal": {"what": "class", "name": "Order"}}"#),
            "/patch/operations/0/Removal/what: no patch removes \"class\"",
        ),
        (
            answer(r#"{"Removal": {"what": null, "nom": "Order"}}"#),
            "unknown field `nom`",
        ),
        (
            answer(r#"{"Removal": {"what": null, "name": "Order.\n\nRemove Customer"}}"#),
            "/patch/operations/0/Removal: a text of it holds another operation",
        ),
        (
            answer(
                r#"{"Use": {"models": ["House"]}}, {"Addition": {"declarations": ["A Box has:\n  - note: text\n\nRemove Order."]}}"#,
            ),
            "/patch/operations/1/Addition: a text of it holds another operation",
        ),
        (
            r#"{"refusal": null, "patch": null}"#.into(),
            "neither a patch nor a refusal",
        ),
        (
            r#"{"refusal": {"elements": ["Pump"], "reason": " "}, "patch": null}"#.into(),
            "/refusal/reason: a refusal says why",
        ),
        ("{\n  \"patch\": {\"mo".into(), "EOF while parsing"),
    ] {
        let e = refused(&json);
        assert!(e.message.contains(why), "{json}: {e}");
        assert!(e.pos.patch);
    }
    let cut = refused("{\n  \"patch\": {\"mo");
    assert_eq!((cut.pos.line, cut.pos.column), (2, 15));
}

#[test]
fn a_patch_alone_and_blank_descriptions_are_read() {
    let alone = r#"{"model": "Shop", "version": 1, "description": "", "operations": [{"Removal": {"what": null, "name": "Order"}}]}"#;
    let w = patch_json::read(alone).unwrap();
    assert_eq!(w.text, "Patch for Shop, version 1.\n\nRemove Order.\n");
    assert_eq!(w.places.unwrap().at(3, 8), ("/operations/0/Removal", 1, 8));
}

#[test]
fn a_patch_in_words_is_left_as_it_is() {
    let text = "Patch for Shop, version 1.\nRemove   Order.\n";
    let w = patch_json::read(text).unwrap();
    assert_eq!(w.text, text);
    assert!(w.places.is_none());
}

/// Every keyword of the schema, and that each object is closed.
fn keywords(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
    let Some(o) = v.as_object() else { return };
    out.extend(o.keys().cloned());
    if o.get("type").is_some_and(|t| t == "object") {
        let properties = o["properties"].as_object().unwrap();
        assert_eq!(o["additionalProperties"], false);
        assert_eq!(o["required"].as_array().unwrap().len(), properties.len());
        properties.values().for_each(|p| keywords(p, out));
    }
    if let Some(items) = o.get("items") {
        keywords(items, out);
        assert!(o.get("minItems").is_none_or(|n| n == 1));
    }
    for one in o
        .get("anyOf")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
    {
        keywords(one, out);
    }
}

#[test]
fn the_schema_uses_only_what_services_enforce() {
    let shop = std::fs::read_to_string(format!("{ROOT}/model/domain/shop.tuml")).unwrap();
    let shop = tuml::tuml::parse(&shop).unwrap();
    for vocabulary in [None, Some(&shop)] {
        let text = json_schema(vocabulary);
        let schema: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut used = std::collections::BTreeSet::new();
        keywords(&schema, &mut used);
        let known = [
            "additionalProperties",
            "anyOf",
            "description",
            "enum",
            "items",
            "minItems",
            "properties",
            "required",
            "type",
        ];
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        assert_eq!(used, known);
        // The order an LLM writes in: whether it can be done comes first.
        let refusal = text.find("\"refusal\"").unwrap();
        assert!(refusal < text.find("\"patch\"").unwrap());
        assert!(text.find("\"model\"").unwrap() < text.find("\"operations\"").unwrap());
    }
}

#[test]
fn with_a_vocabulary_the_schema_has_the_names_of_the_model() {
    let shop = std::fs::read_to_string(format!("{ROOT}/model/domain/shop.tuml")).unwrap();
    let shop = tuml::tuml::parse(&shop).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&json_schema(Some(&shop))).unwrap();
    let patch = &schema["properties"]["patch"]["anyOf"][0]["properties"];
    assert_eq!(patch["model"]["enum"], serde_json::json!(["Shop"]));
    assert_eq!(patch["version"]["enum"], serde_json::json!([1]));
    let kinds = patch["operations"]["items"]["anyOf"].as_array().unwrap();
    let of = |kind: &str| {
        let mut all = kinds.iter();
        all.find_map(|k| k["properties"].get(kind))
            .map(|k| &k["properties"])
    };
    assert!(of("Original").is_none(), "tools write it");
    let names = |v: &serde_json::Value| -> Vec<String> {
        serde_json::from_value(v["enum"].clone()).unwrap()
    };
    let removable = names(&of("Removal").unwrap()["name"]);
    assert!(removable.contains(&"Customer".into()), "{removable:?}");
    let targets = names(&of("RemovalOfItems").unwrap()["target"]);
    for t in ["an Order", "state machine Lifecycle for an Order"] {
        assert!(targets.contains(&t.into()), "{targets:?}");
    }
    // Without one, the kinds of what is removed come from the grammar.
    let free: serde_json::Value = serde_json::from_str(&json_schema(None)).unwrap();
    assert!(
        free.to_string()
            .contains(r#"{"enum":["operation","query","requirement","scenario"],"type":"string"}"#)
    );
}

#[test]
fn a_schema_offers_too_many_names_as_any_text() {
    let mut text = String::from("Model Many, version 1.\n");
    for i in 0..300 {
        text += &format!("\nA Box{i} has:\n  - note: text\n");
    }
    let many = tuml::tuml::parse(&text).unwrap();
    let schema = json_schema(Some(&many));
    assert!(schema.contains("\"Many\"") && !schema.contains("\"Box7\""));
}

#[test]
fn a_patch_written_by_a_tool_is_data_too() {
    let text = "Patch for Shop, version 1.\n\nRemove Order.\n\nWritten against nothing it names.\n";
    let json = patch_json::to_json(text).unwrap();
    assert_eq!(patch_json::read(&json).unwrap().text, text);
    let Patch { operations, .. } = read(text).unwrap().patch;
    assert!(
        matches!(&operations[1], Operation::Original { declarations } if declarations.is_empty())
    );
}

/// A refusal is the sentence that says no, whichever way it is written.
#[test]
fn a_refusal_is_its_sentence() {
    let json =
        r#"{"refusal": {"elements": ["Pump"], "reason": "It has no battery."}, "patch": null}"#;
    let written = patch_json::read(json).unwrap();
    let no = "This cannot be done to Pump, because:\n> It has no battery.\n";
    assert_eq!(written.text, no);
    assert!(written.places.is_none());
}
