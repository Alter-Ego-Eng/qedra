//! Objects that belong to one of two owners (`A Load belongs to a Floor or
//! a Wall.`): the sentence, its IR, its canonical text, patches, and the
//! ends every target reads (`docs/research/exclusive-owners.md`).

use tuml::tuml as text;

const MODEL: &str = "Model Site, version 1.

A Floor has:
  - level: integer from 0 to 20, initially 0

A Wall has:
  - height: integer from 0 to 9000, initially 2700

A Load belongs to a Floor or a Wall and has:
  - weight: integer from 0 to 100000, initially 0

A Marker belongs to a Wall or a Floor.

Association Supports:
  - floor: optional Floor
  - loads: list of Load

Association Carries:
  - loads: list of Load
  - wall: optional Wall

Association Marks:
  - floor: optional Floor
  - markers: list of Marker

Association Tags:
  - wall: optional Wall
  - markers: list of Marker
";

#[test]
fn the_owners_are_classes_of_the_ir_in_the_order_written() {
    let m = text::parse(MODEL).unwrap();
    let class = |n: &str| m.classes.iter().find(|c| c.name == n).unwrap();
    assert_eq!(class("Load").owners, ["Floor", "Wall"]);
    assert_eq!(class("Marker").owners, ["Wall", "Floor"]);
    assert!(class("Floor").owners.is_empty());
    assert_eq!(class("Load").attrs.len(), 1);
    assert!(class("Marker").attrs.is_empty());
}

#[test]
fn the_sentence_is_printed_as_written() {
    let m = text::parse(MODEL).unwrap();
    assert_eq!(text::print(&m).unwrap(), MODEL);
    assert_eq!(text::format(MODEL).unwrap(), MODEL);
}

#[test]
fn the_ends_at_the_owners_are_found_on_either_side() {
    let m = text::parse(MODEL).unwrap();
    let load = m.classes.iter().find(|c| c.name == "Load").unwrap();
    let ends: Vec<&str> = tuml::owners::ends(&m, load)
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(ends, ["Supports.floor", "Carries.wall"]);
}

#[test]
fn an_unknown_owner_is_refused_with_the_classes_known() {
    let e = text::parse(&MODEL.replace("a Floor or a Wall and", "a Floor or a Roof and"))
        .unwrap_err()
        .to_string();
    assert!(e.contains("unknown class Roof"), "{e}");
}

#[test]
fn the_sentence_names_two_owners_joined_by_or() {
    for bad in [
        "a Floor and a Wall and",
        "a Floor or Wall and",
        "a Floor, a Wall and",
    ] {
        let e = text::parse(&MODEL.replace("a Floor or a Wall and", bad));
        assert!(e.is_err(), "accepted: {bad}");
    }
}

#[test]
fn a_patch_gives_owners_to_a_class_that_has_none() {
    let base = MODEL.replace(
        "A Marker belongs to a Wall or a Floor.",
        "A Marker has no attributes.",
    );
    let m = text::apply(
        &base,
        "Patch for Site, version 1.\n\nAdd:\n  A Marker belongs to a Wall or a Floor.\n",
    )
    .unwrap();
    let marker = m.classes.iter().find(|c| c.name == "Marker").unwrap();
    assert_eq!(marker.owners, ["Wall", "Floor"]);
    let e = text::apply(
        MODEL,
        "Patch for Site, version 1.\n\nAdd:\n  A Load belongs to a Wall or a Floor.\n",
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("already belongs to other owners"), "{e}");
}

/// The objects of one owner, newest first: a query whose parameter is an
/// object (`wanted (Floor)`) compared with the end at the owner. The
/// parameter has the owner's class as its type, the end is read as any
/// optional end is, and the sentence prints as written.
#[test]
fn a_query_compares_an_owner_end_with_an_object_parameter() {
    let query = "
Query floor loads with wanted (Floor):
  each Load such that the floor is equal to the wanted, ordered by the weight, highest first.
";
    let model = format!("{MODEL}{query}");
    let m = text::parse(&model).unwrap();
    let q = &m.queries[0];
    assert_eq!(
        q.params[0].r#type,
        tuml::ir::TypeRef::ClassTypeRef {
            target: "Floor".into()
        }
    );
    assert_eq!(
        q.condition,
        Some(tuml::ir::Expr::Binary {
            op: tuml::ir::BinaryOp::Eq,
            lhs: Box::new(tuml::ir::Expr::Linked {
                end: "Supports.floor".into()
            }),
            rhs: Box::new(tuml::ir::Expr::ParamRef {
                name: "wanted".into()
            }),
        })
    );
    assert!(q.ordering.as_ref().is_some_and(|o| o.descending));
    assert_eq!(text::format(&model).unwrap(), model);
    let patched = text::apply(
        MODEL,
        &format!(
            "Patch for Site, version 1.\n\nAdd:\n  {}\n",
            query.trim().replace('\n', "\n  ")
        ),
    )
    .unwrap();
    assert_eq!(patched.queries, m.queries);
}

/// `, in pages of at most N` ends a query, after its order or alone (the
/// gate then asks for the order).
#[test]
fn a_query_gives_its_answers_in_pages() {
    let model = "Model Pages, version 1.\n\nA Run has:\n  - finished: integer from 0 to 9\n\nQuery recent:\n  each Run, ordered by the finished, highest first, in pages of at most 50.\n\nQuery early:\n  each Run, ordered by the finished, in pages of at most 5.\n\nQuery unordered:\n  each Run, in pages of at most 7.\n";
    let m = tuml::tuml::parse(model).unwrap();
    let pages: Vec<_> = m.queries.iter().map(|q| q.page).collect();
    assert_eq!(pages, [Some(50), Some(5), Some(7)]);
    assert_eq!(tuml::tuml::print(&m).unwrap(), model);
    for wrong in [
        "in pages of 50",
        "in pages of at most many",
        "in pages of at most 5.5",
    ] {
        let text = model.replace("in pages of at most 50", wrong);
        assert!(tuml::tuml::parse(&text).is_err(), "{wrong}");
    }
}

/// `with its run` gives the object at an end beside each answer, and `of the
/// run` after the order's key says whose value it is.
#[test]
fn a_query_gives_an_object_beside_each_answer() {
    let model = "Model Uses, version 1.\n\nA Run has:\n  - finished: integer from 0 to 9\n\nA Use has:\n  - version: integer from 1 to 9\n\nAssociation UsedBy:\n  - uses: list of Use\n  - run: Run\n\nQuery newest:\n  each Use with its run, ordered by the finished of the run, highest first.\n\nQuery versions with least (integer from 0 to 9):\n  each Use with its run such that the version is at least the least, ordered by the version.\n";
    let m = tuml::tuml::parse(model).unwrap();
    for q in &m.queries {
        assert_eq!(q.joined.as_deref(), Some("UsedBy.run"));
    }
    let order = |i: usize| m.queries[i].ordering.clone().unwrap();
    assert_eq!(order(0).key.as_deref(), Some("Run.finished"));
    assert_eq!(order(0).end.as_deref(), Some("UsedBy.run"));
    assert_eq!(
        (order(1).key.as_deref(), order(1).end),
        (Some("Use.version"), None)
    );
    assert_eq!(tuml::tuml::print(&m).unwrap(), model);
    let said = |from: &str, to: &str| {
        let e = tuml::tuml::parse(&model.replace(from, to)).unwrap_err();
        e.to_string()
    };
    let unknown = said("Use with its run,", "Use with its walk,");
    assert!(unknown.contains("not the far end"), "{unknown}");
    let value = said("the finished of the run", "the speed of the run");
    assert!(value.contains("Run has no single attribute"), "{value}");
}
