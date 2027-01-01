//! `qed lift --openapi`: the operations named, and no other, become a model
//! that reads and prints; what it cannot say is refused or listed.

use std::path::Path;
use std::process::{Command, Output};

const FILE: &str = "model/fixtures/application/shelves.openapi.json";

fn lift(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .current_dir(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")))
        .args(["lift", "--openapi", FILE])
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn an_operation_becomes_classes_and_an_instance() {
    let out = lift(&["--operations", "shelves_change", "--model", "Shelves"]);
    let (model, notes) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{notes}");
    let committed = std::fs::read_to_string(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .join("model/fixtures/application/shelves.tuml"),
    )
    .unwrap_or_default();
    for said in [
        "Model Shelves, version 1, uses Application.",
        "A Change is abstract.\n> What may be done to a shelf.",
        "A MoveUp is a kind of Change and has:\n  - by mm: integer from 1 to 499\n    > How far.",
        "  - t max: decimal greater than 0 and at most 12.5",
        "  - reason: optional text of at least 3 and at most 200 characters",
        "A ShelfWood is one of: Oak, ScotsPine.",
        "  - tox: optional decimal",
        "  - deep: optional decimal from 0.1 to 5",
        "  - made: optional date",
        "  - boards: list of at most 9 Board",
        "  - thick: integer from 5 to 9007199254740991",
        "The ServiceOperation ShelvesChange has:\n> Changes the shelves of a room.\n  - path: \"/shelves/change\"\n  - accepts: \"ShelvesChangeRequest\"\n  - answers: \"Shelf\"",
        "  - element: \"MoveUp\"\n  - name: \"move-up\"",
        // An object that holds others by name is a list, each with its name.
        "  - fittings: list of at most 9 ShelfFittings\n    > By what they are called.",
        "A ShelfFittings has:\n  - name: text of at most 32 characters",
        "  - element: \"Shelf.fittings\"\n  - value: \"ShelfFittings.name\"",
        "  - element: \"ShelfWood.ScotsPine\"\n  - name: \"scots-pine\"",
    ] {
        assert!(model.contains(said), "{said}\n---\n{model}");
    }
    assert!(
        !model.contains("Unasked") && !model.contains("by_mm"),
        "{model}"
    );
    // What is left out is listed with its place, the reason first.
    for said in [
        "Shelf/properties/grid: a list of lists, or of what may be null: left out",
        "Shelf/properties/id: its pattern is not said: the service checks it",
        "properties/options: it is no object with named values: left out",
    ] {
        assert!(notes.contains(said), "{said}\n---\n{notes}");
    }
    assert_eq!(model, committed, "the fixture shelves.tuml is another");
}

/// Values in a path and a query, for all of a path or for one operation, are
/// values of what it takes, with those of the body.
#[test]
fn values_in_an_address_are_values_of_what_it_takes() {
    let out = lift(&[
        "--operations",
        "shelves_get",
        "shelves_move",
        "--model",
        "Shelves",
    ]);
    let (model, notes) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{notes}");
    for said in [
        "A ShelvesGetRequest has:\n  - at most: optional integer from 1 to 50\n    > How many boards.\n  - shelf id: text of at least 1 and at most 40 characters\n",
        "The ServiceOperation ShelvesGet has:\n> One shelf.\n  - path: \"/shelves/{shelfId}\"\n  - reading: true\n  - accepts: \"ShelvesGetRequest\"\n  - answers: \"Shelf\"",
        "A ShelvesMoveRequest has:\n  - shelf id: text of at least 1 and at most 40 characters\n  - tell: optional email address\n  - tox room: text of at most 40 characters\n",
        "  - path: \"/shelves/{shelfId}/move\"\n  - accepts: \"ShelvesMoveRequest\"\n",
        "  - element: \"ShelvesGetRequest.shelfId\"\n  - name: \"shelfId\"",
    ] {
        assert!(model.contains(said), "{said}\n---\n{model}");
    }
    assert!(!model.contains("sorted"), "{model}");
    for said in [
        "`x-token` in the header is required",
        "a list or an object in an address: left out",
    ] {
        assert!(notes.contains(said), "{said}\n---\n{notes}");
    }
}

#[test]
fn what_a_model_cannot_say_is_refused() {
    for (args, said) in [
        (
            &["--operations", "shelves_import"][..],
            "properties/anything: a value of any type",
        ),
        (
            &["--operations", "shelves_remove"],
            "reads by `GET` and does everything else by `POST`",
        ),
        (
            &["--operations", "shelves_find"],
            "`{shelf}` is no parameter of its path",
        ),
        (
            &["--operations", "shelves_twice"],
            "`shelf` is in the address and in the body",
        ),
        (
            &["--operations", "shelves_among"],
            "a list or an object has no place in an address",
        ),
        (
            &["--operations", "shelves_burn"],
            "no operation is called shelves_burn",
        ),
        (&["--types", "Nothing"], "no schema is called Nothing"),
        (&[], "say which operations"),
    ] {
        let out = lift(args);
        let e = text(&out.stderr);
        assert!(!out.status.success() && e.contains(said), "{said}: {e}");
        assert!(out.stdout.is_empty());
    }
    // A type alone, of a JSON Schema too.
    let out = lift(&["--types", "Board"]);
    assert!(
        text(&out.stdout).contains("A Board has:"),
        "{}",
        text(&out.stderr)
    );
}

/// An `allOf` is an object with the values of each of its parts, and a value
/// that is something or null takes its description from the something.
#[test]
fn the_parts_of_an_all_of_are_one_class() {
    let out = lift(&["--operations", "shelves_finish", "--model", "Shelves"]);
    let (model, notes) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{notes}");
    assert!(
        model.contains(
            "A GivenFinish has:\n  - coats: optional integer from 1 to 5\n    > Of varnish.\n  - waxed: optional boolean\n  - by: text of at most 80 characters\n"
        ),
        "{model}"
    );
    // The part is no class of its own: nothing names it.
    assert!(!model.contains("A Finish has"), "{model}");
    assert!(
        notes.contains("properties/woods: it is no object with named values: left out"),
        "{notes}"
    );
    // A value said in two parts is not chosen between.
    let out = lift(&["--operations", "shelves_finish_twice"]);
    let notes = text(&out.stderr);
    assert!(
        notes.contains("`coats` is said in two parts of its `allOf`"),
        "{notes}"
    );
}
