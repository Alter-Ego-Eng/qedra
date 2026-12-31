//! Walls cut in two, and a stretch of a wall moved by itself.

use super::*;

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

#[test]
fn the_stretch_is_the_border_the_two_named_rooms_share() {
    for data in [TEE, TEE_RECTANGLE, TEE_CLIPPED, TEE_CLIPPED_RECTANGLE] {
        border_of_two_rooms(data);
    }
}

fn border_of_two_rooms(data: &[u8]) {
    let ask = |toward: &str, more: Value| {
        let mut one = json!({
            "wall": id(data, "Wall", "Partition"), "toward": id(data, "Space", toward),
            "byMm": 100, "stretchOnly": true,
        });
        for (k, v) in more.as_object().unwrap() {
            one[k] = v.clone();
        }
        json!({"MoveWall": one})
    };
    let (big, a) = (id(data, "Space", "Big"), id(data, "Space", "A"));
    let area = |b: &Building, name: &str| {
        let room = b.named(&id(data, "Space", name), &["Space"]).unwrap();
        let units = b.units().unwrap();
        let p = &b.prisms(&room).unwrap()[0];
        (
            units.mm(units.mm(p.area())),
            // A polyline repeats its first corner at its end.
            p.corners.len() - usize::from(p.corners.first() == p.corners.last()),
        )
    };
    let before = Building::read(data).unwrap();
    for (toward, away) in [("A", &big), ("Big", &a)] {
        let e = made(data, &[ask(toward, json!({"awayFrom": away}))]);
        let after = &e.building;
        let mut parts: Vec<[f64; 4]> = called(after, "Partition")
            .iter()
            .map(|r| plan_of(after, r))
            .collect();
        parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(parts.len(), 2, "{parts:?}");
        // The stretch is the border of the two rooms (up to the near face of the wall across), and
        // the rest stays.
        let sign = if toward == "A" { 1.0 } else { -1.0 };
        let want = [0.0, 4000.0, 3000.0 + 100.0 * sign, 3200.0 + 100.0 * sign];
        assert!(is_near(parts[0], want), "{toward}: {parts:?}");
        assert!(
            is_near(parts[1], [4000.0, 8100.0, 3000.0, 3200.0]),
            "{parts:?}"
        );
        // The big room, which runs along all of the wall, changes along the stretch only: it has
        // two corners more at each end of it, and room B does not change.
        let (was, now) = (area(&before, "Big"), area(after, "Big"));
        assert!(
            (now.0 - was.0 - 100.0 * 4000.0 * sign).abs() < 1.0,
            "{was:?} {now:?}"
        );
        assert_eq!(now.1, was.1 + 2, "{was:?} {now:?}");
        assert_eq!(area(after, "B"), area(&before, "B"));
        let (was, now) = (area(&before, "A"), area(after, "A"));
        assert!(
            (now.0 - was.0 + 100.0 * 4000.0 * sign).abs() < 1.0,
            "{was:?} {now:?}"
        );
    }
    // Where the other room is not named, the others that change are told.
    let why = refused(data, ask("Big", json!({})));
    assert!(why.contains("would change too"), "{why}");
}

#[test]
fn a_move_farther_than_the_wall_is_thick_closes_the_gap_where_no_wall_across_does() {
    let ask = |toward: &str, away: &str, by: i64| {
        json!({"MoveWall": {
            "wall": id(TEE, "Wall", "Partition"), "toward": id(TEE, "Space", toward),
            "awayFrom": id(TEE, "Space", away), "byMm": by, "stretchOnly": true,
        }})
    };
    // The walls called Partition, each as a box in the plan of the world: x from, x to, y from,
    // y to, in millimetres.
    let parts = |b: &Building| {
        let units = b.units().unwrap();
        let mut all: Vec<[f64; 4]> = called(b, "Partition")
            .iter()
            .map(|r| {
                let c = &b.prisms(r).unwrap()[0].corners;
                let at = |k: usize| units.mm(c.iter().map(|v| v[k]).fold(f64::INFINITY, f64::min));
                let to =
                    |k: usize| units.mm(c.iter().map(|v| v[k]).fold(f64::NEG_INFINITY, f64::max));
                [at(0), to(0), at(1), to(1)]
            })
            .collect();
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all
    };
    // Towards the small room 300 mm, the wall is 200 mm thick: the wall across (4000 to 4100)
    // closes the gap that is left between the stretch and the wall in line, and nothing is added.
    let e = made(TEE, &[ask("A", "Big", 300)]);
    let all = parts(&e.building);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(is_near(all[0], [0.0, 4000.0, 3300.0, 3500.0]), "{all:?}");
    assert!(is_near(all[1], [4000.0, 8100.0, 3000.0, 3200.0]), "{all:?}");
    // Away from it no wall across is on that side: the end of the wall in line, a piece as long
    // as the wall is thick, is made wider to reach the stretch.
    let e = made(TEE, &[ask("Big", "A", 300)]);
    let all = parts(&e.building);
    assert_eq!(all.len(), 3, "{all:?}");
    assert!(is_near(all[0], [0.0, 4000.0, 2700.0, 2900.0]), "{all:?}");
    assert!(is_near(all[1], [4000.0, 4200.0, 2700.0, 3200.0]), "{all:?}");
    assert!(is_near(all[2], [4200.0, 8100.0, 3000.0, 3200.0]), "{all:?}");
}

#[test]
fn the_closing_piece_is_no_longer_than_the_wall_is_free_of_holes() {
    let ask = |data: &[u8]| {
        json!({"MoveWall": {
            "wall": id(data, "Wall", "Partition"), "toward": id(data, "Space", "Big"),
            "awayFrom": id(data, "Space", "A"), "byMm": 300, "stretchOnly": true,
        }})
    };
    // Towards the big room no wall across closes the step. A window begins 150 mm from the cut:
    // the piece is 150 mm long, not 200.
    let e = made(TEE_WINDOW, &[ask(TEE_WINDOW)]);
    let b = &e.building;
    let units = b.units().unwrap();
    let mut x: Vec<(f64, f64)> = called(b, "Partition")
        .iter()
        .map(|r| {
            let c = &b.prisms(r).unwrap()[0].corners;
            let at =
                |f: fn(f64, f64) -> f64, init: f64| units.mm(c.iter().map(|v| v[0]).fold(init, f));
            (at(f64::min, f64::INFINITY), at(f64::max, f64::NEG_INFINITY))
        })
        .collect();
    x.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(x.len(), 3, "{x:?}");
    assert!(
        (x[1].0 - 4000.0).abs() < 1e-3 && (x[1].1 - 4150.0).abs() < 1e-3,
        "{x:?}"
    );
    // A window begins 50 mm from the cut: no room for a piece: refused, and nothing changed.
    let why = refused(TEE_NEAR, ask(TEE_NEAR));
    assert!(
        why.contains("a window or door of it begins less than 100 mm"),
        "{why}"
    );
}

/// The corners of a space in the plan, in millimetres, without the repeated first one.
fn plan_corners(b: &Building, id: &str) -> Vec<(f64, f64)> {
    let units = b.units().unwrap();
    let room = b.named(id, &["Space"]).unwrap();
    let mut c: Vec<(f64, f64)> = b.prisms(&room).unwrap()[0]
        .corners
        .iter()
        .map(|v| (units.mm(v[0]), units.mm(v[1])))
        .collect();
    if c.first() == c.last() {
        c.pop();
    }
    c
}

/// How far two spaces run along each other on the same line: the length of the
/// sides of the one that lie on a side of the other.
fn shared_edge(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let sides = |p: &[(f64, f64)]| -> Vec<((f64, f64), (f64, f64))> {
        (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect()
    };
    let mut total = 0.0;
    for (p, q) in sides(a) {
        for (r, s) in sides(b) {
            let (vertical, level) = ((p.0 - q.0).abs() < 1e-3, (p.1 - q.1).abs() < 1e-3);
            if vertical && (r.0 - s.0).abs() < 1e-3 && (p.0 - r.0).abs() < 1e-3 {
                let (lo, hi) = (
                    p.1.min(q.1).max(r.1.min(s.1)),
                    p.1.max(q.1).min(r.1.max(s.1)),
                );
                total += (hi - lo).max(0.0);
            } else if level && (r.1 - s.1).abs() < 1e-3 && (p.1 - r.1).abs() < 1e-3 {
                let (lo, hi) = (
                    p.0.min(q.0).max(r.0.min(s.0)),
                    p.0.max(q.0).min(r.0.max(s.0)),
                );
                total += (hi - lo).max(0.0);
            }
        }
    }
    total
}

/// The partition between a long room and two small ones, with a wall across that ends at it,
/// moved 200 mm (twice its thickness) towards one of the small rooms: the long room gains
/// the stretch against that room, and the foot of the wall across stays wall; no two spaces
/// that did not touch before touch after it.
#[test]
fn a_stretch_that_ends_at_a_wall_across_leaves_that_wall_standing() {
    let before = Building::read(FORK).unwrap();
    let space = |n: &str| id(FORK, "Space", n);
    let area = |b: &Building, n: &str| {
        let units = b.units().unwrap();
        let room = b.named(&space(n), &["Space"]).unwrap();
        units.mm(units.mm(b.prisms(&room).unwrap()[0].area()))
    };
    let touching = |b: &Building| -> Vec<f64> {
        let names = ["Long", "South", "North"];
        let mut out = Vec::new();
        for i in 0..3 {
            for j in i + 1..3 {
                let a = plan_corners(b, &space(names[i]));
                let c = plan_corners(b, &space(names[j]));
                out.push(shared_edge(&a, &c));
            }
        }
        out
    };
    // Long and South, Long and North, South and North: none touches another, but through
    // the walls between them (their sides are 100 mm apart).
    assert!(touching(&before).iter().all(|t| *t == 0.0));
    for (toward, long, small, name) in [
        ("North", 20.46e6, 4.14e6, "North"),
        ("South", 20.32e6, 2.88e6, "South"),
    ] {
        let e = made(
            FORK,
            &[json!({"MoveWall": {
                "wall": id(FORK, "Wall", "Partition"), "toward": space(toward),
                "awayFrom": space("Long"), "byMm": 200, "stretchOnly": true,
            }})],
        );
        let after = &e.building;
        let (a, s) = (area(after, "Long"), area(after, name));
        assert!((a - long).abs() < 1.0, "{toward}: Long {a} want {long}");
        assert!((s - small).abs() < 1.0, "{toward}: {name} {s} want {small}");
        assert!(
            touching(after).iter().all(|t| *t == 0.0),
            "{toward}: spaces touch: {:?}",
            touching(after)
        );
    }
}
