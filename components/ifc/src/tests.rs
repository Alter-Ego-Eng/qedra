//! The three flats of `tests/files`, made by `tests/make.py`, edited.

use std::collections::BTreeMap;

use crate::building::Record;

use super::*;

const FLAT_4: &[u8] = include_bytes!("../tests/files/flat-4.ifc");
const FLAT_2X3: &[u8] = include_bytes!("../tests/files/flat-2x3.ifc");
const FLAT_4X3: &[u8] = include_bytes!("../tests/files/flat-4x3.ifc");
const ALL: [&[u8]; 3] = [FLAT_4, FLAT_2X3, FLAT_4X3];
const ROW: &[u8] = include_bytes!("../tests/files/row-2x3.ifc");
const ROOMS: &[u8] = include_bytes!("../tests/files/rooms-2x3.ifc");
const SLAB: &[u8] = include_bytes!("../tests/files/slab-4.ifc");

/// The GlobalId of the thing of that kind and name.
fn id(data: &[u8], class: &str, name: &str) -> String {
    let b = Building::read(data).unwrap();
    let found = b
        .of_class(class)
        .map(|r| b.at(r))
        .find(|r| r.said("name") == name);
    found.unwrap().said("globalId").to_string()
}

fn edits(all: &[Value]) -> Value {
    json!({"edits": all})
}

fn made(data: &[u8], all: &[Value]) -> Edited {
    let e = edit(data, &edits(all)).unwrap_or_else(|e| panic!("{e}"));
    let model = format::model(format::EDITS).unwrap();
    Metamodel::new(&model)
        .object_at("Report", &e.report, "report")
        .unwrap();
    e
}

fn refused(data: &[u8], one: Value) -> String {
    edit(data, &edits(&[one])).unwrap_err().to_string()
}

/// The records of a file by number, as they are written.
fn records(b: &Building) -> BTreeMap<String, Vec<String>> {
    let d = &b.document;
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in 0..d.len() {
        let text = d.text()[d.span(r)].to_string();
        out.entry(d.id(r).unwrap_or_else(|| panic!("{r} {text}")).to_string())
            .or_default()
            .push(text);
    }
    out
}

/// The records of `data` that `e` wrote otherwise, and how many it added; all
/// else is the same byte for byte, the text between the records too.
fn differing(data: &[u8], e: &Edited) -> (Vec<(String, String)>, usize) {
    let old = Building::read(data).unwrap();
    let (a, b) = (records(&old), records(&e.building));
    let changed: Vec<(String, String)> = (a.iter())
        .filter(|(n, text)| b.get(*n) != Some(text))
        .map(|(n, text)| (text[0].clone(), b[n][0].clone()))
        .collect();
    // Undone from the report, the file is the first one again.
    let mut text = e.building.document.text().to_string();
    for c in e.report["changed"].as_array().unwrap() {
        let (from, to) = (
            c["newText"].as_str().unwrap(),
            c["oldText"].as_str().unwrap(),
        );
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for r in e.report["added"].as_array().unwrap() {
        text = text.replacen(&format!("{end}{}", r["text"].as_str().unwrap()), "", 1);
    }
    assert_eq!(text, **old.document.text());
    (changed, b.len() - a.len())
}

fn fill(data: &[u8], name: &str) -> Value {
    let seen = look(&Building::read(data).unwrap()).unwrap();
    let all = seen["fills"].as_array().unwrap();
    all.iter().find(|f| f["name"] == name).unwrap().clone()
}

fn whys(e: &Edited) -> Vec<String> {
    let all = e.report["uncertain"].as_array().unwrap();
    let one = |u: &Value| {
        format!(
            "{} {}",
            u["type"].as_str().unwrap(),
            u["why"].as_str().unwrap()
        )
    };
    all.iter().map(one).collect()
}

#[test]
fn what_is_seen_is_the_same_flat_in_three_ways_of_writing_it() {
    for (data, unit) in ALL.into_iter().zip([1.0, 1000.0, 304.8]) {
        let b = Building::read(data).unwrap();
        assert_eq!(b.bytes(), data);
        let seen = look(&b).unwrap();
        let near = seen["millimetresPerUnit"].as_f64().unwrap();
        assert!((near - unit).abs() < 1e-9);
        let areas: Vec<f64> = (seen["spaces"].as_array().unwrap().iter())
            .map(|s| s["area"].as_f64().unwrap())
            .collect();
        assert_eq!(areas, [12.0, 12.0]);
        let size = |name: &str| {
            let f = fill(data, name);
            assert_eq!(f["why"], Value::Null, "{f}");
            ["width", "height", "bottom"].map(|k| f[k].as_f64().unwrap().round() as i64)
        };
        assert_eq!(size("Window 1"), [1200, 1400, 1000]);
        assert_eq!(size("Door"), [800, 2100, 100]);
        assert_eq!(fill(data, "Door")["swing"], "SINGLE_SWING_LEFT");
    }
    let seen = look(&Building::read(FLAT_4X3).unwrap()).unwrap();
    assert_eq!(seen["spaces"][0]["longName"], "Küche");
    assert_eq!(seen["kept"].as_array().unwrap().len(), 2);
}

#[test]
fn a_space_is_renamed_in_its_own_record_alone() {
    for data in ALL {
        let space = id(data, "Space", "2");
        let e = made(
            data,
            &[json!({"RenameSpace": {"space": space, "longName": "Bébé's room"}})],
        );
        let (changed, added) = differing(data, &e);
        assert_eq!((changed.len(), added), (1, 0));
        assert!(
            changed[0]
                .1
                .contains("'B\\X2\\00E9\\X0\\b\\X2\\00E9\\X0\\''s room'"),
            "{changed:?}"
        );
        let back = b_long_name(&e.building, &space);
        assert_eq!(back, "Bébé's room");
        // There and back.
        let old = b_long_name(&Building::read(data).unwrap(), &space);
        let undo = json!({"RenameSpace": {"space": space, "longName": old}});
        let again = made(&e.building.bytes(), &[undo]);
        assert_eq!(again.building.bytes(), data);
    }
    let space = id(FLAT_4, "Space", "2");
    let e = made(
        FLAT_4,
        &[json!({"RenameSpace": {"space": space, "longName": "Study", "name": "1"}})],
    );
    let told = whys(&e);
    assert!(
        told[0].contains("Rooms.Room of the space is its name of before"),
        "{told:?}"
    );
    assert!(told[1].contains("has the same name now"), "{told:?}");
}

fn b_long_name(b: &Building, id: &str) -> String {
    b.named(id, &["Space"])
        .unwrap()
        .said("longName")
        .to_string()
}

#[test]
fn a_use_is_said_for_one_space_of_those_that_share_the_property() {
    let space = id(FLAT_4, "Space", "2");
    let one = json!({"UseSpace": {"space": space, "use": "Study"}});
    let e = made(FLAT_4, std::slice::from_ref(&one));
    let (changed, added) = differing(FLAT_4, &e);
    // The space, and the relation it leaves; the set, a property and a relation.
    assert_eq!((changed.len(), added), (2, 3), "{changed:?}");
    let b = &e.building;
    let had = |name: &str| -> Vec<String> {
        let s = b.named(&id(FLAT_4, "Space", name), &["Space"]).unwrap();
        (b.relations(&s.number, "Defines", "objects").iter())
            .flat_map(|d| b.find(d.said("definition")).unwrap().list("properties"))
            .map(|p| b.find(&p).unwrap())
            .filter(|p| p.said("name") == "OccupancyType")
            .map(|p| p.fields["value"]["text"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        (had("1"), had("2")),
        (vec!["Dwelling".into()], vec!["Study".into()])
    );
    // The same file and the same edit: the same bytes, new GlobalIds included.
    assert_eq!(
        made(FLAT_4, std::slice::from_ref(&one)).building.bytes(),
        b.bytes()
    );
    let named = json!({"UseSpace": {"space": space, "use": "Study", "property": "Rooms.Room"}});
    let e = made(FLAT_4, &[named]);
    assert!(
        e.building
            .document
            .text()
            .contains("IFCPROPERTYSINGLEVALUE('Room',$,IFCLABEL('Study'),$)")
    );
    let none = json!({"UseSpace": {"space": space, "use": "Study", "property": "Rooms.Colour"}});
    assert!(refused(FLAT_4, none).contains("has no property Rooms.Colour"));
}

#[test]
fn a_window_is_made_wider_with_its_hole() {
    for data in ALL {
        let window = id(data, "Window", "Window 1");
        let one = |by: i64| json!({"Widen": {"element": window, "byMm": by}});
        let e = made(data, &[one(300)]);
        let new = e.building.bytes();
        differing(data, &e);
        let f = fill(&new, "Window 1");
        assert!((f["width"].as_f64().unwrap() - 1500.0).abs() < 1e-3);
        assert_eq!(f["height"], fill(data, "Window 1")["height"]);
        // The other window, which shared its numbers, is as it was.
        assert_eq!(fill(&new, "Window 2"), fill(data, "Window 2"));
        assert_eq!(fill(&new, "Door"), fill(data, "Door"));
        let b = &e.building;
        let w = b.named(&window, &["Window"]).unwrap();
        let said = b.number_of(&w, "overallWidth").unwrap() * b.units().unwrap().metres;
        assert!((said - 1.5).abs() < 1e-9);
        // There and back: the same sizes, in the same words where nothing was
        // copied.
        let back = made(&new, &[one(-300)]);
        assert_eq!(
            fill(&back.building.bytes(), "Window 1"),
            fill(data, "Window 1")
        );
        if data == FLAT_4X3 {
            assert_eq!(e.report["added"], json!([]));
        }
        for one in back.report["changed"].as_array().unwrap() {
            let n = one["number"].as_str().unwrap();
            let was = written(&Building::read(data).unwrap(), n);
            let refers = e.report["added"] != json!([]);
            assert!(
                refers || was == one["newText"],
                "{was} became {}",
                one["newText"]
            );
        }
    }
}

#[test]
fn quantities_follow_and_what_is_not_known_is_told() {
    let window = id(FLAT_4, "Window", "Window 1");
    let one = |by: i64| json!({"Widen": {"element": window, "byMm": by}});
    let e = made(FLAT_4, &[one(300)]);
    let text = e.building.document.text();
    for new in [
        "IFCQUANTITYLENGTH('Width',$,$,1500.,$)",
        "IFCQUANTITYLENGTH('Perimeter',$,$,5800.,$)",
        "IFCQUANTITYAREA('Area',$,$,2.1,$)",
        "IFCQUANTITYVOLUME('Volume',$,$,0.63,$)",
        "IFCQUANTITYAREA('NetSideArea',$,$,19.71,$)",
        "IFCQUANTITYVOLUME('NetVolume',$,$,5.913,$)",
        "IFCQUANTITYAREA('GrossSideArea',$,$,23.49,$)",
    ] {
        assert!(text.contains(new), "{new}");
    }
    let told = whys(&e);
    let says = |what: &str| told.iter().any(|t| t.contains(what));
    assert!(
        says("IFCPROPERTYSINGLEVALUE the property Sizes.Ordered width is the size of before"),
        "{told:?}"
    );
    assert!(
        says("IFCRELSPACEBOUNDARY a boundary between a space and the window"),
        "{told:?}"
    );
    assert!(says("IFCWINDOWTYPE the type of the window"), "{told:?}");
    // The drawing's numbers were shared: a copy, and the way back is of the
    // same sizes but not of the same records.
    assert_eq!(e.report["added"].as_array().unwrap().len(), 1);
}

#[test]
fn a_hole_moves_only_the_end_it_is_asked_to() {
    for data in ALL {
        let window = id(data, "Window", "Window 1");
        let ends = |data: &[u8]| {
            let b = Building::read(data).unwrap();
            let u = b.units().unwrap();
            let h = b.hole(&b.named(&window, &["Window"]).unwrap(), &u).unwrap();
            [h.width.0, h.width.1, h.height.0, h.height.1].map(|x| u.mm(x))
        };
        let old = ends(data);
        for (edit, moved) in [
            (
                json!({"Widen": {"element": window, "byMm": 200, "about": "Start"}}),
                [0.0, 200.0, 0.0, 0.0],
            ),
            (
                json!({"Widen": {"element": window, "byMm": 200, "about": "End"}}),
                [-200.0, 0.0, 0.0, 0.0],
            ),
            (
                json!({"RaiseSill": {"window": window, "byMm": 150}}),
                [0.0, 0.0, 150.0, 0.0],
            ),
            (
                json!({"RaiseSill": {"window": window, "byMm": -150}}),
                [0.0, 0.0, -150.0, 0.0],
            ),
            (
                json!({"RaiseHead": {"element": window, "byMm": 100}}),
                [0.0, 0.0, 0.0, 100.0],
            ),
        ] {
            let e = made(data, std::slice::from_ref(&edit));
            differing(data, &e);
            let new = ends(&e.building.bytes());
            for i in 0..4 {
                assert!(
                    (new[i] - old[i] - moved[i]).abs() < 1e-3,
                    "{edit}: {old:?} {new:?}"
                );
            }
            // The window goes with its hole: its body measured alone.
            let b = &e.building;
            let w = b.named(&window, &["Window"]).unwrap();
            let r = &b.representations(&w).unwrap()[0];
            let frame = b.placement(w.text("placement")).unwrap();
            let body = b.body(&r.list("items")[0], frame).unwrap().solid;
            let (from, to, _) = body.extent(openings::UP).unwrap();
            let u = b.units().unwrap();
            assert!((u.mm(from) - new[2]).abs() < 1e-3 && (u.mm(to) - new[3]).abs() < 1e-3);
        }
    }
}

#[test]
fn a_drawing_shared_by_a_type_is_stretched_or_left_only_when_asked() {
    for data in [FLAT_4, FLAT_2X3] {
        let door = id(data, "Door", "Door");
        let one = |how: Value| json!({"Widen": {"element": door, "byMm": 100, "drawing": how}});
        let why = refused(data, one(Value::Null));
        assert!(why.contains("say whether to stretch that drawing"), "{why}");
        let e = made(data, &[one("Leave".into())]);
        assert!(
            whys(&e)
                .iter()
                .any(|w| w.contains("keeps its old size, as asked"))
        );
        let e = made(data, &[one("Stretch".into())]);
        differing(data, &e);
        let text = e.building.document.text();
        assert!(text.contains("3DNONUNIFORM($,$,"), "{text}");
        assert!(text.contains(",1.125,$,1.,1.)"), "{text}");
        assert_eq!(fill(&e.building.bytes(), "Door")["width"], 900.0);
        let undo = json!({"Widen": {"element": door, "byMm": -100, "drawing": "Stretch"}});
        let back = made(&e.building.bytes(), &[undo]).building;
        if data == FLAT_4 {
            assert_eq!(back.bytes(), data);
        }
        assert!(!back.document.text().contains("NONUNIFORM"));
        assert!(back.document.misfits().is_empty());
    }
}

#[test]
fn a_door_swings_the_other_way_and_the_doors_of_its_type_do_not() {
    let swing = |data: &[u8], to: &str| json!({"SwingDoor": {"door": id(data, "Door", "Door"), "swing": to}});
    // Its own type: changed there. Said by the door itself: there.
    for data in [FLAT_4, FLAT_4X3] {
        let e = made(data, &[swing(data, "SingleRight")]);
        assert_eq!(differing(data, &e).0.len(), 1);
        assert_eq!(
            fill(&e.building.bytes(), "Door")["swing"],
            "SINGLE_SWING_RIGHT"
        );
        let back = made(&e.building.bytes(), &[swing(data, "SingleLeft")]);
        assert_eq!(back.building.bytes(), data);
    }
    let e = made(FLAT_4X3, &[swing(FLAT_4X3, "Double")]);
    assert_eq!(
        fill(&e.building.bytes(), "Door")["swing"],
        "DOUBLE_PANEL_SINGLE_SWING"
    );
    // A type of two doors: a copy for this one, with sets and relation.
    let e = made(FLAT_2X3, &[swing(FLAT_2X3, "SingleRight")]);
    let (changed, added) = differing(FLAT_2X3, &e);
    assert_eq!((changed.len(), added), (1, 4), "{changed:?}");
    let new = e.building.bytes();
    assert_eq!(fill(&new, "Door")["swing"], "SINGLE_SWING_RIGHT");
    assert_eq!(fill(&new, "House door")["swing"], "SINGLE_SWING_LEFT");
    // No GlobalId is had twice.
    let b = &e.building;
    let text = b.document.text();
    let mut ids: Vec<&str> = text
        .split('\'')
        .filter(|t| identity::is_global_id(t))
        .collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all);
}

#[test]
fn what_cannot_be_done_is_refused_in_words() {
    let window = id(FLAT_4, "Window", "Window 1");
    let two = id(FLAT_4, "Window", "Window 2");
    let door = id(FLAT_4, "Door", "Door");
    for (one, why) in [
        (
            json!({"Widen": {"element": window, "byMm": 3500}}),
            "beyond its end",
        ),
        (
            json!({"Widen": {"element": window, "byMm": 3000, "about": "Start"}}),
            "would meet the hole",
        ),
        (
            json!({"Widen": {"element": two, "byMm": 2500, "about": "Start"}}),
            "beyond its end",
        ),
        (
            json!({"Widen": {"element": window, "byMm": -1195}}),
            "would be 5 mm wide",
        ),
        (
            json!({"RaiseHead": {"element": window, "byMm": 500}}),
            "beyond its top",
        ),
        (
            json!({"RaiseSill": {"window": door, "byMm": 100}}),
            "only a window has a sill",
        ),
        (
            json!({"Widen": {"element": window, "byMm": 0}}),
            "changes nothing",
        ),
        (
            json!({"Widen": {"element": "North", "byMm": 10}}),
            "names nothing",
        ),
        (
            json!({"Widen": {"element": "#1", "byMm": 10}}),
            "is no window or door, but IFCPERSON",
        ),
        (json!({"Widen": {"element": window}}), "byMm"),
        (json!({"Move": {}}), "no kind of Edit"),
        (
            json!({"RenameSpace": {"space": "0000000000000000000000", "name": "x"}}),
            "nothing in the file has",
        ),
    ] {
        let said = refused(FLAT_4, one.clone());
        assert!(said.contains(why), "{one}: {said}");
    }
    // One number twice: neither is taken for the other.
    let n = Building::read(FLAT_4X3).unwrap();
    let twice = n.document.id(n.document.doubled()[0] as usize).unwrap();
    let said = refused(
        FLAT_4X3,
        json!({"RenameSpace": {"space": twice, "name": "x"}}),
    );
    assert!(said.contains("two records of the file"), "{said}");
    for (data, why) in [
        (&b"PK\x03\x04"[..], "no IFC file in clear text"),
        (
            b"ISO-10303-21;HEADER;FILE_SCHEMA(('AP214'));",
            "written in AP214",
        ),
        (b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));", "line 3"),
    ] {
        let said = edit(data, &edits(&[])).unwrap_err().to_string();
        assert!(said.contains(why), "{said}");
    }
    // One of several is refused: none is made.
    let all = [
        json!({"Widen": {"element": window, "byMm": 100}}),
        json!({"Widen": {"element": window, "byMm": 9000}}),
    ];
    let said = edit(FLAT_4, &edits(&all)).unwrap_err().to_string();
    assert!(said.starts_with("edit 2: "), "{said}");
}

#[test]
fn a_wall_drawn_by_its_faces_is_not_measured_but_told() {
    // The body of the south wall becomes one of a kind that is not measured.
    let text = String::from_utf8(FLAT_4.to_vec()).unwrap();
    let b = Building::read(FLAT_4).unwrap();
    let wall = b
        .of_class("Wall")
        .map(|r| b.at(r))
        .find(|w| w.said("name") == "South")
        .unwrap();
    let body = b.representations(&wall).unwrap()[0].list("items")[0].clone();
    let old = written(&b, &body);
    let faces = text.replace(&old, &format!("{body}=IFCFACETEDBREP(#1);"));
    let window = id(FLAT_4, "Window", "Window 1");
    let one = json!({"Widen": {"element": window, "byMm": 2000}});
    let e = made(faces.as_bytes(), &[one]);
    let told = whys(&e);
    assert!(
        told.iter()
            .any(|t| t.starts_with("IFCWALLSTANDARDCASE whether it has room")),
        "{told:?}"
    );
}

fn areas(data: &[u8]) -> Vec<f64> {
    let seen = look(&Building::read(data).unwrap()).unwrap();
    let all = seen["spaces"].as_array().unwrap();
    all.iter().map(|s| s["area"].as_f64().unwrap()).collect()
}

#[test]
fn a_wall_between_two_rooms_moves_with_its_door_and_both_rooms() {
    for data in ALL {
        let one = |to: &str, by: i64| {
            json!({"MoveWall": {
                "wall": id(data, "Wall", "Middle"), "toward": id(data, "Space", to), "byMm": by,
            }})
        };
        let e = made(data, &[one("2", 500)]);
        let new = e.building.bytes();
        differing(data, &e);
        // Half a metre of three metres' width.
        assert_eq!(areas(&new), [13.5, 10.5]);
        let measure = |data: &[u8], name: &str| {
            let b = Building::read(data).unwrap();
            let u = b.units().unwrap();
            let r = b.named(&id(data, "Door", name), &["Door"]).unwrap();
            let h = b.hole(&r, &u).unwrap();
            let body = b.prisms(&h.opening).unwrap();
            let p = body[0].corners[0];
            (h.width.1 - h.width.0, [u.mm(p[0]), u.mm(p[1])])
        };
        let (old, now) = (measure(data, "Door"), measure(&new, "Door"));
        assert!((old.0 - now.0).abs() < 1e-9);
        let far = ((now.1[0] - old.1[0]).powi(2) + (now.1[1] - old.1[1]).powi(2)).sqrt();
        assert!((far - 500.0).abs() < 1e-3, "{far}");
        for name in ["Window 1", "Window 2"] {
            assert_eq!(fill(&new, name), fill(data, name));
        }
        let back = made(&new, &[one("1", 500)]);
        assert_eq!(areas(&back.building.bytes()), [12.0, 12.0]);
        if e.report["added"] == json!([]) {
            assert_eq!(back.building.bytes(), data);
        }
        let why = refused(data, one("2", 3950));
        assert!(why.contains("is too small for the wall"), "{why}");
    }
}

#[test]
fn an_outer_wall_takes_the_walls_that_end_at_it_along() {
    // The north wall lies over the ends of the others.
    let north = |to: &str, by: i64| {
        json!({"MoveWall": {
            "wall": id(FLAT_2X3, "Wall", "North"), "toward": id(FLAT_2X3, "Space", to), "byMm": by,
            "wholeWall": true, "outerWall": true,
        }})
    };
    let e = made(FLAT_2X3, &[north("1", 200)]);
    assert_eq!(areas(&e.building.bytes()), [11.2, 11.2]);
    let length = |name: &str| {
        let b = &e.building;
        let w = b.named(&id(FLAT_2X3, "Wall", name), &["Wall"]).unwrap();
        (b.units().unwrap().mm(b.straight(&w).unwrap().size().0)).round()
    };
    assert_eq!(
        ["West", "Middle", "East", "South"].map(length),
        [2800.0, 2800.0, 2800.0, 8700.0]
    );
    // The west wall ends at the south and the north one: they would not reach it.
    let west = json!({"MoveWall": {
        "wall": id(FLAT_2X3, "Wall", "West"), "toward": id(FLAT_2X3, "Space", "1"), "byMm": 100,
        "wholeWall": true, "outerWall": true,
    }});
    made(FLAT_2X3, &[west]);
    let far = json!({"MoveWall": {
        "wall": id(FLAT_2X3, "Wall", "West"), "toward": id(FLAT_2X3, "Space", "2"), "byMm": 100,
    }});
    assert!(refused(FLAT_2X3, far).contains("is not beside the space"));
    // The house door is in the south wall, at the living room; the hole of a
    // door in a wall that becomes shorter has to stay in it.
    let south = json!({"MoveWall": {
        "wall": id(FLAT_2X3, "Wall", "South"), "toward": id(FLAT_2X3, "Space", "1"), "byMm": 1200,
        "wholeWall": true, "outerWall": true,
    }});
    let why = refused(FLAT_2X3, south);
    assert!(why.contains("shorter than the place of its hole"), "{why}");
}

#[test]
fn records_that_nobody_described_are_known_by_number_and_reference() {
    // A kind of a program's own, a record of several types, lower case.
    let own = "#900=!OWN_THING('it''s',(#1,#2),.U.);\n#901=(A(*)B(#900,'C:\\plans\\#3'));\n#902 = ifcwall ( $ ) ;\nENDSEC;\n\nEND-";
    let text = String::from_utf8(FLAT_4.to_vec()).unwrap();
    let text = text.replace("ENDSEC;\n\nEND-", own);
    let b = Building::read(text.as_bytes()).unwrap();
    let refers = |n: &str| -> Vec<String> {
        let r = b.document.find(n).unwrap();
        b.document.refers_to(r).map(String::from).collect()
    };
    assert_eq!(
        (refers("#900"), refers("#901")),
        (vec!["#1".into(), "#2".into()], vec!["#900".into()])
    );
    assert_eq!(b.get("#901").unwrap().text("type"), None);
    let space = id(FLAT_4, "Space", "2");
    let e = made(
        text.as_bytes(),
        &[json!({"RenameSpace": {"space": space, "name": "3"}})],
    );
    assert!(e.building.document.text().contains(own));
    assert_eq!(e.report["kept"], json!([]));
}

/// What the report says of each thing that has a name: the reasons by the name.
fn told(e: &Edited) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for u in e.report["uncertain"].as_array().unwrap() {
        if let Some(name) = u["name"].as_str() {
            let why = u["why"].as_str().unwrap().to_string();
            out.entry(name.to_string()).or_default().push(why);
        }
    }
    out
}

/// The GlobalId of a thing of a kind that has no rule.
fn other(data: &[u8], name: &str) -> String {
    let b = Building::read(data).unwrap();
    let all = b.drawn_things();
    let found = all.iter().find(|r| r.said("name") == name).unwrap();
    found.said("globalId").to_string()
}

/// From where to where a thing goes along x, in millimetres, and what it is made of.
fn reach(b: &Building, name: &str) -> (i64, i64) {
    let all = b.drawn_things();
    let r = all.iter().find(|r| r.said("name") == name).unwrap();
    let parts = b.drawn(r, &Shared::default()).unwrap();
    let x = parts.iter().flat_map(|d| &d.loops[0]).map(|p| p[0]);
    let (from, to) = x.fold((f64::MAX, f64::MIN), |s, x| (s.0.min(x), s.1.max(x)));
    let u = b.units().unwrap();
    (u.mm(from).round() as i64, u.mm(to).round() as i64)
}

fn middle(data: &[u8], to: &str, by: i64) -> Value {
    json!({"MoveWall": {
        "wall": id(data, "Wall", "Middle"), "toward": id(data, "Space", to), "byMm": by,
    }})
}

#[test]
fn floors_and_ceilings_that_end_at_a_wall_go_with_it() {
    let e = made(ROOMS, &[middle(ROOMS, "2", 500)]);
    differing(ROOMS, &e);
    let b = &e.building;
    for (name, is) in [
        ("Tiles living", (0, 4500)),
        ("Tiles bed", (4600, 8100)),
        ("Ceiling living", (0, 4500)),
        ("Floor living", (-300, 4550)),
        ("Floor bed", (4550, 8400)),
        ("Roof living", (-300, 4550)),
        ("Roof bed", (4550, 8400)),
        ("Strip under the wall", (4500, 4600)),
        ("Beam over the wall", (3950, 4150)),
    ] {
        assert_eq!(reach(b, name), is, "{name}");
    }
    // Their quantities go with them: 4.85 by 3.6 metres.
    let text = b.document.text();
    assert!(text.contains("IFCQUANTITYAREA('GrossArea',$,$,17.46)"));
    assert!(text.contains("IFCQUANTITYVOLUME('GrossVolume',$,$,3.492)"));
    let told = told(&e);
    let names: Vec<&str> = told.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Area",
            "Beam over the wall",
            "Bookcase",
            "Cladding",
            "Column at the end",
            "Column in the south wall",
            "Wardrobe"
        ],
        "{told:?}"
    );
    assert!(
        told["Wardrobe"][0].contains("stands where the wall is now"),
        "{told:?}"
    );
    assert!(
        told["Bookcase"][0].contains("stood against the wall"),
        "{told:?}"
    );
    assert!(
        told["Beam over the wall"][0].contains("lies on the wall"),
        "{told:?}"
    );
    assert!(
        whys(&e)
            .iter()
            .any(|w| w.contains("the property Roof.Area is the size of before"))
    );
    assert!(told.values().all(|w| w.len() == 1), "{told:?}");
    // And back.
    let back = made(&b.bytes(), &[middle(ROOMS, "1", 500)]);
    for name in ["Tiles living", "Floor bed", "Strip under the wall"] {
        let first = Building::read(ROOMS).unwrap();
        assert_eq!(reach(&back.building, name), reach(&first, name));
    }
}

#[test]
fn a_slab_under_both_rooms_is_right_as_it_is() {
    let e = made(SLAB, &[middle(SLAB, "1", 500)]);
    differing(SLAB, &e);
    let told = told(&e);
    // Neither the slabs that go through nor the beam across, nor the wall upstairs, which stands on
    // the slab.
    let names: Vec<&str> = told.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Bookcase",
            "Column in the south wall",
            "North",
            "North 2",
            "Stair",
            "Wardrobe"
        ],
        "{told:?}"
    );
    assert!(
        told["Stair"][0].contains("only how far it reaches"),
        "{told:?}"
    );
    for u in e.report["uncertain"].as_array().unwrap() {
        if u["name"] == "Stair" {
            assert_eq!(u["globalId"], other(SLAB, "Stair"));
            assert_eq!(u["type"], "IFCSTAIR");
        }
    }
}

#[test]
fn a_floor_that_follows_is_sure_to_or_is_told() {
    let text = String::from_utf8(ROOMS.to_vec()).unwrap();
    let b = Building::read(ROOMS).unwrap();
    let tiles = (b.drawn_things().into_iter())
        .find(|r| r.said("name") == "Tiles bed")
        .unwrap();
    // The file says that the tiles are those of the other room's: it is not
    // beside the wall, if there is a third.
    let space = b.named(&id(ROOMS, "Space", "1"), &["Space"]).unwrap();
    let line = written(&b, &space.number);
    let third = line
        .replace(&format!("{}=", space.number), "#900=")
        .replace(&id(ROOMS, "Space", "1"), "0000000000000000000900")
        .replace(space.said("shape"), "$");
    let covers = "IFCRELCOVERSSPACES('0000000000000000000901',$,$,$,#900,(";
    let text = text.replace(
        "ENDSEC;\n\nEND-",
        &format!("{third}\n#901={covers}{}));\nENDSEC;\n\nEND-", tiles.number),
    );
    let e = made(text.as_bytes(), &[middle(ROOMS, "2", 500)]);
    let told = told(&e);
    assert!(
        told["Tiles bed"][0].contains("belongs to the space"),
        "{told:?}"
    );
    assert_eq!(reach(&e.building, "Tiles bed"), (4100, 8100));
    assert_eq!(reach(&e.building, "Floor bed"), (4550, 8400));
}

#[test]
fn a_wall_that_borders_more_than_two_rooms_moves_only_when_that_is_meant() {
    let of = |wall: &str, more: Value| {
        let mut one = json!({
            "wall": id(FLAT_2X3, "Wall", wall), "toward": id(FLAT_2X3, "Space", "1"), "byMm": 100,
        });
        for (k, v) in more.as_object().unwrap() {
            one[k] = v.clone();
        }
        json!({"MoveWall": one})
    };
    let why = refused(FLAT_2X3, of("North", json!({})));
    assert!(why.contains("\"outerWall\": true"), "{why}");
    let why = refused(FLAT_2X3, of("North", json!({"outerWall": true})));
    assert!(
        why.contains("the space 'Camera'") && why.contains("\"wholeWall\": true"),
        "{why}"
    );
    let e = made(
        FLAT_2X3,
        &[of("North", json!({"outerWall": true, "wholeWall": true}))],
    );
    assert!(
        whys(&e)
            .iter()
            .any(|w| w.contains("borders it too, and it became smaller"))
    );
    let bed = id(FLAT_2X3, "Space", "2");
    made(FLAT_2X3, &[of("Middle", json!({"awayFrom": bed}))]);
    let why = refused(
        FLAT_2X3,
        of("North", json!({"awayFrom": bed, "wholeWall": true})),
    );
    assert!(why.contains("is not between"), "{why}");
}

/// Where a wall is in plan, in millimetres: along it and across it.
fn plan_of(b: &Building, r: &Record) -> [f64; 4] {
    let units = b.units().unwrap();
    let s = b.straight(r).unwrap();
    [
        s.plan.along.0,
        s.plan.along.1,
        s.plan.across.0,
        s.plan.across.1,
    ]
    .map(|x| units.mm(x))
}

fn is_near(got: [f64; 4], want: [f64; 4]) -> bool {
    got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3)
}

#[test]
fn a_stretch_of_a_wall_moves_by_itself_when_it_is_cut_at_the_wall_across() {
    let wall = id(FLAT_2X3, "Wall", "North");
    let ask = |by: i64| {
        json!({"MoveWall": {
            "wall": wall, "toward": id(FLAT_2X3, "Space", "1"), "byMm": by,
            "outerWall": true, "stretchOnly": true,
        }})
    };
    let e = made(FLAT_2X3, &[ask(100)]);
    let after = &e.building;
    let mut parts: Vec<[f64; 4]> = called(after, "North")
        .iter()
        .map(|r| plan_of(after, r))
        .collect();
    parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // Cut at the far face of the wall across (4100); the stretch is 100 mm nearer the room.
    assert_eq!(parts.len(), 2, "{parts:?}");
    assert!(
        is_near(parts[0], [-300.0, 4100.0, 2900.0, 3200.0]),
        "{parts:?}"
    );
    assert!(
        is_near(parts[1], [4100.0, 8400.0, 3000.0, 3300.0]),
        "{parts:?}"
    );
    // The walls that end at the stretch are shorter by as much.
    for name in ["Middle", "West"] {
        let p = plan_of(after, &called(after, name)[0]);
        assert!((p[1] - 2900.0).abs() < 1e-3, "{name} {p:?}");
    }
    // Farther than the wall is thick, the step could not be closed by the wall in line: refused.
    let why = refused(FLAT_2X3, ask(250));
    assert!(why.contains("farther than it is thick"), "{why}");
    // Windows and the door of the stretch go with it.
    let south = json!({"MoveWall": {
        "wall": id(FLAT_2X3, "Wall", "South"), "toward": id(FLAT_2X3, "Space", "1"),
        "byMm": 100, "outerWall": true, "stretchOnly": true,
    }});
    let e = made(FLAT_2X3, &[south]);
    let stretch = called(&e.building, "South")
        .into_iter()
        .map(|r| (plan_of(&e.building, &r), r))
        .find(|(p, _)| p[0] < 0.0)
        .unwrap();
    assert!(
        stretch.0[1] > 4000.0 && stretch.0[1] < 4200.0,
        "{:?}",
        stretch.0
    );
    assert_eq!(
        e.building
            .relations(&stretch.1.number, "Voids", "element")
            .len(),
        2,
        "the two holes of room 1 go with the stretch: a window and the door of the house"
    );
}

#[test]
fn a_stretch_in_the_middle_of_a_wall_moves_with_two_cuts() {
    let wall = id(ROW, "Wall", "North");
    let ask = |by: i64| {
        json!({"MoveWall": {
            "wall": wall, "toward": id(ROW, "Space", "2"), "byMm": by,
            "outerWall": true, "stretchOnly": true,
        }})
    };
    let e = made(ROW, &[ask(100)]);
    let after = &e.building;
    let mut parts: Vec<[f64; 4]> = called(after, "North")
        .iter()
        .map(|r| plan_of(after, r))
        .collect();
    parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // Cut at the far faces of the two walls across: they are in the stretch.
    assert_eq!(parts.len(), 3, "{parts:?}");
    assert!(
        is_near(parts[0], [-300.0, 4000.0, 3000.0, 3300.0]),
        "{parts:?}"
    );
    assert!(
        is_near(parts[1], [4000.0, 8200.0, 2900.0, 3200.0]),
        "{parts:?}"
    );
    assert!(
        is_near(parts[2], [8200.0, 12500.0, 3000.0, 3300.0]),
        "{parts:?}"
    );
    for name in ["Left", "Right"] {
        let p = plan_of(after, &called(after, name)[0]);
        assert!((p[1] - 2900.0).abs() < 1e-3, "{name} {p:?}");
    }
}

/// The walls of a file with this name, by number.
fn called(b: &Building, name: &str) -> Vec<Record> {
    b.of_class("Wall")
        .map(|r| b.at(r))
        .filter(|r| r.said("name") == name)
        .collect()
}

/// The wall a window is in, by its hole.
fn wall_of(b: &Building, window: &str) -> String {
    let w = b.get(window).unwrap();
    let fills = b.relations(&w.number, "Fills", "element");
    let opening = fills[0].said("opening").to_string();
    let voids = b.relations(&opening, "Voids", "opening");
    voids[0].said("element").to_string()
}

#[test]
fn a_wall_is_cut_in_two_where_no_hole_is_and_its_holes_go_with_their_part() {
    for data in ALL {
        let wall = id(data, "Wall", "South");
        let cut = |at: i64| json!({"SplitWall": {"wall": wall, "atMm": at}});
        let e = made(data, &[cut(4350)]);
        let (before, after) = (Building::read(data).unwrap(), &e.building);
        assert_eq!(called(&before, "South").len(), 1);
        let mut parts = called(after, "South");
        assert_eq!(parts.len(), 2);
        parts.sort_by_key(|r| r.said("globalId") != wall);
        let (first, second) = (&parts[0], &parts[1]);
        // The first part is the wall, the second a new one with an identity of its own.
        assert_eq!(first.said("globalId"), wall);
        assert!(crate::identity::is_global_id(second.said("globalId")));
        assert_ne!(first.said("globalId"), second.said("globalId"));
        let units = after.units().unwrap();
        let length = |r: &Record| units.mm(after.straight(r).unwrap().size().0);
        assert!((length(first) - 4350.0).abs() < 1e-3, "{}", length(first));
        assert!((length(second) - 4350.0).abs() < 1e-3, "{}", length(second));
        // Each window is in the part it stands in.
        let (one, two) = (
            id(data, "Window", "Window 1"),
            id(data, "Window", "Window 2"),
        );
        let number = |g: &str| after.named(g, &["Window"]).unwrap().number;
        assert_eq!(wall_of(after, &number(&one)), first.number);
        assert_eq!(wall_of(after, &number(&two)), second.number);
        let holes = |b: &Building, n: &str| b.relations(n, "Voids", "element").len();
        assert_eq!(
            holes(after, &first.number) + holes(after, &second.number),
            holes(&before, &first.number),
            "no hole is lost"
        );
        for part in &parts {
            // Both are in the storey, of the same type and with the same properties.
            let inside = |n: &str| after.relations(n, "Contained", "objects").len();
            assert_eq!(inside(&part.number), inside(&first.number));
            assert!(inside(&part.number) >= 1);
        }
        let told = whys(&e);
        assert!(
            told.iter().any(|w| w.contains("made from the wall")),
            "{told:?}"
        );
        // The two parts are what the wall was: the rooms are the same.
        assert_eq!(areas(&e.building.bytes()), areas(data));
        // A cut in a hole, and a part too short, are refused.
        let why = refused(data, cut(2000));
        assert!(why.contains("is cut by the cut"), "{why}");
        let why = refused(data, cut(50));
        assert!(why.contains("less than 100 mm"), "{why}");
        let why = refused(data, cut(8680));
        assert!(why.contains("less than 100 mm"), "{why}");
    }
}

#[test]
fn what_is_in_front_of_a_larger_window_is_told() {
    for data in [ROOMS, SLAB] {
        let window = id(data, "Window", "Window 1");
        let one = |kind: &str, by: i64, more: Value| {
            let who = if kind == "RaiseSill" {
                "window"
            } else {
                "element"
            };
            let mut e = json!({who: window, "byMm": by});
            for (k, v) in more.as_object().unwrap() {
                e[k] = v.clone();
            }
            made(data, &[json!({kind: e})])
        };
        let names = |e: &Edited| {
            told(e)
                .into_keys()
                .filter(|n| n != "1200 x 1400")
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&one("Widen", 200, json!({"about": "Start"}))),
            ["Chest", "Cladding", "Lintel"]
        );
        assert_eq!(
            names(&one("Widen", 200, json!({"about": "End"}))),
            ["Cladding", "Lintel"]
        );
        assert_eq!(
            names(&one("RaiseHead", 100, json!({}))),
            ["Cladding", "Lintel"]
        );
        assert_eq!(names(&one("RaiseSill", -100, json!({}))), ["Cladding"]);
        // The wall between the rooms, and a column in it.
        let two = id(data, "Window", "Window 2");
        let wide = json!({"Widen": {"element": two, "byMm": 1500, "about": "End"}});
        let why = refused(data, wide);
        assert!(why.contains("would reach the wall 'Middle'"), "{why}");
    }
}

#[test]
fn a_wall_does_not_end_in_a_window() {
    let why = refused(ROOMS, middle(ROOMS, "1", 2000));
    assert!(
        why.contains("would end in the hole of the window 'Window 1'"),
        "{why}"
    );
}

#[test]
fn a_property_that_says_the_old_use_is_told_with_its_name() {
    let space = id(FLAT_4, "Space", "2");
    let one = |use_: &str| json!({"UseSpace": {"space": space, "use": use_}});
    // The use was in no attribute, and in a property of another name.
    let text = String::from_utf8(FLAT_4.to_vec()).unwrap();
    let text = text.replace(
        "'Room',$,IFCLABEL('Bedroom')",
        "'Kind',$,IFCLABEL('Dwelling')",
    );
    let e = made(text.as_bytes(), &[one("Study")]);
    let all = whys(&e);
    let says = |t: &str| all.iter().any(|w| w.contains(t));
    assert!(
        says("the property Rooms.Kind still says the old use, 'Dwelling'"),
        "{all:?}"
    );
    assert!(says("\"property\": \"Rooms.Kind\""), "{all:?}");
    let text = text.replace("'Kind',$,IFCLABEL('Dwelling')", "'Kind',$,IFCLABEL('bed')");
    let e = made(text.as_bytes(), &[one("Study")]);
    assert!(
        whys(&e)
            .iter()
            .any(|w| w.contains("says 'bed', which may be a use"))
    );
}

#[test]
fn a_shape_that_two_floors_share_is_copied_first() {
    // The ceiling is drawn by the tiles' own shape, as later versions allow.
    let b = Building::read(ROOMS).unwrap();
    let all = b.drawn_things();
    let shape = |name: &str| {
        let r = all.iter().find(|r| r.said("name") == name).unwrap();
        (r.number.clone(), r.said("shape").to_string())
    };
    let ((_, tiles), (ceiling, own)) = (shape("Tiles bed"), shape("Ceiling bed"));
    let line = written(&b, &ceiling);
    let text = String::from_utf8(ROOMS.to_vec()).unwrap();
    let text = text.replace(
        &line,
        &line.replace(&format!("{own},"), &format!("{tiles},")),
    );
    let e = made(text.as_bytes(), &[middle(ROOMS, "2", 500)]);
    differing(text.as_bytes(), &e);
    for name in ["Tiles bed", "Ceiling bed"] {
        assert_eq!(reach(&e.building, name), (4600, 8100), "{name}");
    }
}
