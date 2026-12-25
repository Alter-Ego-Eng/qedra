//! Making an abstract class picks the mapping by the kind of the source
//! object, as ATL's rules do; two mappings equally close are an error.

use qed_model::tuml;
use serde_json::json;

const SOURCE: &str = "Model Shapes, version 1.

A Drawing has:
  - shapes: list of Shape

A Shape is abstract.

A Circle is a kind of Shape and has:
  - radius: integer

A Square is a kind of Shape and has:
  - side: integer
";

const TARGET: &str = "Model Sizes, version 1.

A Sizes has:
  - sizes: list of Size

A Size is abstract.

A Round is a kind of Size and has:
  - across: integer

A Box is a kind of Size and has:
  - width: integer
";

fn run(extra: &str) -> Result<serde_json::Value, String> {
    let t = tuml::transformation::parse(&format!(
        "Transformation Measure, version 1, from Shapes to Sizes.

Make a Sizes from a Drawing:
  - sizes: a Size from the shapes of the drawing

Make a Round from a Circle:
  - across: the radius of the circle

Make a Box from a Square:
  - width: the side of the square
{extra}"
    ))
    .map_err(|e| format!("{e:?}"))?;
    let (source, target) = (tuml::parse(SOURCE).unwrap(), tuml::parse(TARGET).unwrap());
    qed_transform::run(
        &t,
        &[&source],
        &target,
        &[json!({"shapes": [{"Square": {"side": 3}}, {"Circle": {"radius": 2}}]})],
    )
}

#[test]
fn an_abstract_class_is_made_by_the_mapping_of_the_kind() {
    assert_eq!(
        run("").unwrap(),
        json!({"sizes": [{"Box": {"width": 3}}, {"Round": {"across": 2}}]})
    );
}

#[test]
fn two_mappings_equally_close_are_an_error() {
    let e = run("
Make a Round from a Square:
  - across: the side of the square
")
    .unwrap_err();
    assert!(e.contains("two mappings make a Size from a Square"), "{e}");
}

/// The first definition that applies is taken: one for a class written
/// after one for a class above it would never be, and is refused.
#[test]
fn a_definition_hidden_by_an_earlier_one_is_an_error() {
    let e = run("
The size of a Shape is 0.

The size of a Circle is the radius of the circle.
")
    .unwrap_err();
    assert!(
        e.contains(
            "\"the size of\" a Circle is never used: the definition for a Shape comes first"
        ),
        "{e}"
    );
    // In the other order, each is used.
    run("
The size of a Circle is the radius of the circle.

The size of a Shape is 0.
")
    .unwrap();
}

/// `the words of` is a naming convention: an attribute of that name could
/// never be read, and is refused instead of hidden.
#[test]
fn a_definition_named_as_a_phrase_of_the_language_is_an_error() {
    for name in ["words", "constant case"] {
        let e = run(&format!(
            "\nThe {name} of a Circle is the radius of the circle.\n"
        ))
        .unwrap_err();
        assert!(e.contains("could never be read"), "{e}");
    }
}
