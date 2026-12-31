//! Holes drawn as two bodies.

use super::*;

const TWIN_4: &[u8] = include_bytes!("../../tests/files/twin-4.ifc");
const TWIN_UNEVEN_4: &[u8] = include_bytes!("../../tests/files/twin-uneven-4.ifc");

/// A hole drawn as two bodies (the same rectangle extruded from the plane in the middle of the wall,
/// each way) is one box: every edit that is made of a hole drawn as one is made of it, and each of
/// the bodies takes the change.
#[test]
fn a_hole_drawn_as_two_bodies_of_one_rectangle_is_one_box() {
    let edit_of = |data: &[u8], what: &str, name: &str, by: i64, about: Option<&str>| {
        let who = id(data, if name == "Door" { "Door" } else { "Window" }, name);
        let key = if what == "RaiseSill" {
            "window"
        } else {
            "element"
        };
        let mut one = json!({ key: who, "byMm": by, "drawing": "Leave" });
        if let Some(a) = about {
            one["about"] = a.into();
        }
        json!({ what: one })
    };
    for (what, name, by, about) in [
        ("Widen", "Window 1", 300, None),
        ("Widen", "Window 1", 200, Some("Start")),
        ("Widen", "Window 2", -200, Some("End")),
        ("Widen", "Door", 100, None),
        ("RaiseSill", "Window 1", 100, None),
        ("RaiseHead", "Window 2", -100, None),
    ] {
        let one = edit_of(FLAT_4, what, name, by, about);
        let twin = edit_of(TWIN_4, what, name, by, about);
        let (a, b) = (made(FLAT_4, &[one]), made(TWIN_4, &[twin]));
        // What is told of the window and the door is what is told of those of one body.
        for n in ["Window 1", "Window 2", "Door"] {
            // The numbers of the records differ: the file has more of them.
            let told = |e: &Edited| {
                let mut f = fill(&e.building.bytes(), n);
                f.as_object_mut().unwrap().remove("number");
                f
            };
            assert_eq!(told(&a), told(&b), "{what} {name} {by} {about:?}: {n}");
        }
        // Both bodies of the hole took the change: they are still one box.
        let units = b.building.units().unwrap();
        let element = b
            .building
            .named(
                &id(TWIN_4, if name == "Door" { "Door" } else { "Window" }, name),
                &["Window", "Door"],
            )
            .unwrap();
        let hole = b.building.hole(&element, &units).unwrap();
        assert_eq!(hole.more.len(), 1);
        for k in [hole.wide, openings::UP] {
            let (first, second) = (
                hole.body.solid.extent(k).unwrap(),
                hole.more[0].solid.extent(k).unwrap(),
            );
            assert!(
                (first.0 - second.0).abs() < 1e-6 && (first.1 - second.1).abs() < 1e-6,
                "{what} {name}: {first:?} {second:?}"
            );
        }
    }
}

#[test]
fn bodies_that_are_not_one_box_are_still_refused() {
    // The second body of each hole is 100 mm wider than the first: two boxes, not one.
    let who = id(TWIN_UNEVEN_4, "Window", "Window 1");
    let why = refused(
        TWIN_UNEVEN_4,
        json!({"Widen": {"element": who, "byMm": 100, "drawing": "Leave"}}),
    );
    assert!(
        why.contains("is drawn as 2 bodies, not as one box"),
        "{why}"
    );
}
