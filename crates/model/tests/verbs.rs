//! Associations read as verbs (step 37d, asked for by step 49): a reading
//! declared with an association, and the relative clauses that use it,
//! resolved to the navigation and quantifiers the gate already reads.

use tuml::ir::Expr;

const SITE: &str = "Model Site, version 1.

A House has:
  - storey height: measure in millimetres from 2000 to 4000, initially 2700

Rule \"spaces are usable\" for a House:
  for each space that the house contains, the target area of the space is at least 4.

Rule \"no tiny space\" for a House:
  there is no space that the house contains such that the target area of the space is less than 2.

Rule \"fits the parcel\" for a House:
  the storey height is less than the depth of the parcel that the house stands on.

A Parcel has:
  - depth: measure in millimetres from 1000 to 100000, initially 20000

A Space has:
  - target area: measure in square metres from 0 to 200, initially 12

Rule \"in a house\" for a Space:
  the storey height of the house that contains the space is at least 2000.

Association Contains:
  - house: House
  - spaces: list of Space
  - the house contains the spaces

Association SitedOn:
  - house: House
  - parcel: Parcel
  - the house stands on the parcel
";

/// The same model, written with the ends' names.
const PLAIN: &str = "Model Site, version 1.

A House has:
  - storey height: measure in millimetres from 2000 to 4000, initially 2700

Rule \"spaces are usable\" for a House:
  for each space of the spaces, the target area of the space is at least 4.

Rule \"no tiny space\" for a House:
  not (there is a space of the spaces such that the target area of the space is less than 2).

Rule \"fits the parcel\" for a House:
  the storey height is less than the depth of the parcel.

A Parcel has:
  - depth: measure in millimetres from 1000 to 100000, initially 20000

A Space has:
  - target area: measure in square metres from 0 to 200, initially 12

Rule \"in a house\" for a Space:
  the storey height of the house is at least 2000.

Association Contains:
  - house: House
  - spaces: list of Space
  - the house contains the spaces

Association SitedOn:
  - house: House
  - parcel: Parcel
  - the house stands on the parcel
";

#[test]
fn readings_are_declared_and_printed() {
    let m = tuml::parse(SITE).unwrap();
    let r = &m.associations[1].readings[0];
    assert_eq!(
        (r.subject.as_str(), r.verb.as_str(), r.object.as_str()),
        ("SitedOn.house", "stands on", "SitedOn.parcel")
    );
    // The canonical print names the ends; `qed fmt` keeps the verbs.
    assert_eq!(tuml::print(&m).unwrap(), PLAIN);
    assert_eq!(tuml::format(SITE).unwrap(), SITE);
}

#[test]
fn relative_clauses_mean_the_navigation_they_read_as() {
    let verbs = tuml::parse(SITE).unwrap();
    let plain = tuml::parse(PLAIN).unwrap();
    assert_eq!(verbs, plain);
    let fits = &verbs.classes[0].invariants[2].expr;
    let json = serde_json::to_string(fits).unwrap();
    assert!(
        json.contains("{\"Linked\":{\"end\":\"SitedOn.parcel\"}}"),
        "{json}"
    );
    assert!(matches!(
        &verbs.classes[0].invariants[0].expr,
        Expr::LinkedEach { all: true, end, .. } if end == "Contains.spaces"
    ));
}

#[test]
fn wrong_readings_and_clauses_are_refused() {
    for (from, to, why) in [
        (
            "  - the house stands on the parcel",
            "  - the house has in its garden the parcel",
            "\"has\" cannot be part of a verb",
        ),
        (
            "  - the house stands on the parcel",
            "  - the home stands on the parcel",
            "two ends of the association",
        ),
        (
            "the parcel that the house stands on",
            "the parcel that the house sits on",
            "matches no reading",
        ),
        (
            "the parcel that the house stands on",
            "the spaces that the house contains",
            "are a list",
        ),
        (
            "for each space that the house contains,",
            "for each parcel that the house stands on,",
            "is one object",
        ),
    ] {
        assert!(SITE.contains(from), "{from}");
        let all: Vec<String> = tuml::problems(&SITE.replace(from, to))
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(all.iter().any(|e| e.contains(why)), "{to}: {all:?}");
    }
    // An irregular participle, from qed's list (`held` for `holds`).
    let held = FORMS
        .replace(
            "  - the trees belong to the house\n",
            "  - the trees belong to the house\n  - the house holds the trees\n",
        )
        .replace("tree that belongs to", "tree that is held by");
    let m = tuml::parse(&held).unwrap();
    assert!(matches!(&m.classes[0].invariants[1].expr,
        Expr::LinkedEach { end, .. } if end == "Planted.trees"));
}

/// Verbs agree in number, and transitive readings read in the passive
/// (step 37h).
const FORMS: &str = "Model Site, version 1.

A House has:
  - storey height: measure in millimetres from 2000 to 4000, initially 2700

Rule \"spaces are usable\" for a House:
  for each space that is contained by the house, the target area of the space is at least 4.

Rule \"trees are tall\" for a House:
  for each tree that belongs to the house, the height of the tree is at least 1.

Rule \"some stop\" for a House:
  there is a bus that is stopped at by the house such that the line of the bus is at least 1.

A Space has:
  - target area: measure in square metres from 0 to 200, initially 12

Rule \"in a house\" for a Space:
  the storey height of the house that the space lies in is at least 2000.

A Tree has:
  - height: integer from 0 to 50, initially 3

Rule \"planted\" for a Tree:
  the storey height of the house that the tree belongs to is at least 2000.

A Bus has:
  - line: integer from 0 to 99, initially 1

Association Contains:
  - house: House
  - spaces: list of Space
  - the house contains the spaces
  - the spaces lie in the house

Association Planted:
  - house: House
  - trees: list of Tree
  - the trees belong to the house

Association Stops:
  - house: House
  - buses: list of Bus
  - the house stops at the buses
";

#[test]
fn verbs_agree_and_read_in_the_passive() {
    let m = tuml::parse(FORMS).unwrap();
    let ends: Vec<String> = m.classes[0]
        .invariants
        .iter()
        .map(|i| match &i.expr {
            Expr::LinkedEach { end, .. } => end.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(ends, ["Contains.spaces", "Planted.trees", "Stops.buses"]);
    assert_eq!(tuml::format(FORMS).unwrap(), FORMS);
    for (from, to, why) in [
        ("is contained by", "is held by", "matches no reading"),
        ("is contained by", "is holdenn by", "past participle"),
        ("is contained by", "is containned by", "matches no reading"),
        (
            "the space lies in",
            "the space lie inside",
            "matches no reading",
        ),
    ] {
        let all: Vec<String> = tuml::problems(&FORMS.replace(from, to))
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(all.iter().any(|e| e.contains(why)), "{to}: {all:?}");
    }
    // An irregular participle, from qed's list (`held` for `holds`).
    let held = FORMS
        .replace(
            "  - the trees belong to the house\n",
            "  - the trees belong to the house\n  - the house holds the trees\n",
        )
        .replace("tree that belongs to", "tree that is held by");
    let m = tuml::parse(&held).unwrap();
    assert!(matches!(&m.classes[0].invariants[1].expr,
        Expr::LinkedEach { end, .. } if end == "Planted.trees"));
}

/// A many-to-many association and a quantifier over one of its ends
/// inside an `or` (asked by ink): the canonical print names a list end
/// that is the plural of its class in the singular as the reading's
/// subject (`the door opens onto the halls`, never `the doors opens`),
/// and keeps the parentheses around a quantifier between connectors, so
/// the gate reads its own print as written.
#[test]
fn many_to_many_readings_and_quantifiers_between_connectors_print_as_they_read() {
    let written = "Model Rooms, version 1.

A Hall has:
  - size: integer from 0 to 10, initially 0

Rule \"reachable\" for a Hall:
  the size is equal to 1 or (there is a door of the doors such that the width of the door is equal to 2 and the size is equal to 3) or the size is equal to 4.

A Door has:
  - width: integer from 0 to 10, initially 0

Association Opens:
  - doors: list of Door
  - halls: list of Hall
  - the door opens onto the hall
";
    let m = tuml::parse(written).unwrap();
    let printed = tuml::print(&m).unwrap();
    assert!(
        printed.contains("  - the door opens onto the halls\n"),
        "{printed}"
    );
    assert!(
        printed.contains(
            "the size is equal to 1 or (there is a door of the doors such that the width of the door is equal to 2 and the size is equal to 3) or the size is equal to 4."
        ),
        "{printed}"
    );
    assert_eq!(tuml::parse(&printed).unwrap(), m);
    assert_eq!(tuml::format(written).unwrap(), written);
    // A reading written with its subject in the plural keeps its verb in
    // the singular, so the canonical print agrees.
    let plural = written.replace(
        "  - the door opens onto the hall\n",
        "  - the doors open onto the halls\n",
    );
    let m = tuml::parse(&plural).unwrap();
    assert_eq!(m.associations[0].readings[0].verb, "opens onto");
    let printed = tuml::print(&m).unwrap();
    assert!(
        printed.contains("  - the door opens onto the halls\n"),
        "{printed}"
    );
    assert_eq!(tuml::parse(&printed).unwrap(), m);
}
