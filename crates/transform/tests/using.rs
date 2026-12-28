//! Transformations that use others (`using Reading`), the objects of a
//! class within a value (`each Kind within …`), and the length of a text
//! (steps 54d and 56c).

use qed_model::transformation::Transformation;
use qed_model::tuml;

const SOURCE: &str = "Model Shapes, version 1.

A Shapes has:
  - kinds: list of Kind

A Kind has:
  - name: text
  - parts: list of Part

A Part has:
  - name: text
  - inner: list of Part
";

const TARGET: &str = "Model Names, version 1.

A Names has:
  - entries: list of text
";

fn parse(text: &str) -> Transformation {
    tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn using(text: &str, others: &[&str]) -> Result<Transformation, String> {
    qed_transform::using(parse(text), &|name| {
        let found = others.iter().map(|t| parse(t)).find(|t| t.name == name)?;
        Some(Ok(found))
    })
}

fn run(t: &Transformation) -> Result<serde_json::Value, String> {
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let input = serde_json::json!({ "kinds": [
        { "name": "USD", "parts": [
            { "name": "coin", "inner": [{ "name": "rim", "inner": [] }] },
            { "name": "note", "inner": [] },
        ] },
        { "name": "itemCount", "parts": [] },
    ] });
    qed_transform::run(t, &[&source], &target, &[input])
}

const READING: &str = "Transformation Reading, version 1, from Shapes.

The label of a Kind is the pascal case of the name of the kind.

The all of a Kind are each Part within the kind such that the length of the name of the part is at most 4 sorted by the name of the part.
";

const NAMING: &str = "Transformation Naming, version 1, from Shapes to Names using Reading.

Make a Names from a Shapes:
  - entries: the label of the kinds of the shapes followed by the name of the all of the kinds of the shapes
";

#[test]
fn a_transformation_uses_the_definitions_of_another() {
    for text in [READING, NAMING] {
        assert_eq!(tuml::transformation::print(&parse(text)), text);
    }
    let t = using(NAMING, &[READING]).unwrap();
    assert!(t.uses.is_empty());
    assert_eq!(
        run(&t).unwrap(),
        serde_json::json!({ "entries": ["Usd", "ItemCount", "coin", "note", "rim"] })
    );
}

/// Its own definition of an attribute stands instead of the one used.
#[test]
fn its_own_definition_comes_first() {
    let own = NAMING.replace(
        "Make a Names",
        "The label of a Kind is \"kind\".\n\nMake a Names",
    );
    let t = using(&own, &[READING]).unwrap();
    assert_eq!(run(&t).unwrap()["entries"][0], "kind");
}

#[test]
fn what_cannot_be_used_is_refused() {
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let e = qed_transform::check(&parse(NAMING), &[&source], &target).unwrap_err();
    assert!(e.contains("Naming uses Reading"), "{e}");
    let e = using(NAMING, &[]).unwrap_err();
    assert_eq!(e, "no transformation Reading, which Naming uses");
    let e = using(NAMING, &[&READING.replace("from Shapes", "from Forms")]).unwrap_err();
    assert!(e.contains("the same metamodels in the same order"), "{e}");
    let e = using(
        NAMING,
        &[&READING.replace("from Shapes", "from Shapes to Forms")],
    )
    .unwrap_err();
    assert!(e.contains("another metamodel"), "{e}");
    // Without a target, nothing can be made.
    let maker = NAMING.replace(" to Names using Reading", "");
    let e = qed_transform::check(&parse(&maker), &[&source], &target).unwrap_err();
    assert!(e.contains("names no target metamodel"), "{e}");
    // One that only defines attributes is checked by itself.
    qed_transform::check(&parse(READING), &[&source], &target).unwrap();
}

/// Two that use each other are each read once.
#[test]
fn uses_may_go_round() {
    let reading = READING.replace("from Shapes.", "from Shapes using Naming.");
    let t = using(NAMING, &[&reading, NAMING]).unwrap();
    assert_eq!(t.derived.len(), 2);
}
