//! What a building has that can be edited, with its sizes: for a person or a
//! program to choose from, and to judge an edit by.

use serde_json::{Value, json};

use crate::building::{Building, Done, Record};
use crate::draft::Draft;
use crate::geometry::is_body;
use crate::units::Units;

/// The records that are not as their kind is written.
pub fn kept(b: &Building) -> Vec<Value> {
    let d = &b.document;
    let misfits = d.misfits().iter().filter_map(|r| {
        let p = d.misfit(*r as usize)?;
        Some(json!({"number": d.id(*r as usize), "line": p.line, "why": p.message}))
    });
    let doubled = d.doubled().iter().map(|r| {
        json!({
            "number": d.id(*r as usize),
            "line": d.place(*r as usize).0,
            "why": "another record has the same number: neither is changed",
        })
    });
    misfits.chain(doubled).collect()
}

/// How a door opens, as the file says it.
pub fn swing(b: &Building, door: &Record) -> Option<String> {
    let of_type = Draft::new(b, "").swinging_type(door);
    let said = of_type.as_ref().unwrap_or(door).text("operation")?;
    Some(said.trim_matches('.').to_string())
}

fn round(x: f64) -> f64 {
    let r = (x * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The spaces, walls, windows and doors of a building with their sizes in millimetres
/// and square metres, and why some have none.
pub fn look(b: &Building) -> Done<Value> {
    let units = b.units()?;
    let mm = |x: f64| round(units.mm(x));
    let spaces: Vec<Value> = (b.of_class("Space").map(|r| b.at(r)))
        .map(|s| {
            let prisms = b.prisms(&s);
            let area = prisms.as_ref().ok().map(|all| {
                let square = units.metres * units.metres;
                let sum: f64 = all.iter().map(|p| p.area()).sum();
                (sum * square * 1e6).round() / 1e6
            });
            json!({
                "globalId": s.text("globalId"),
                "number": s.number,
                "name": s.text("name"),
                "longName": s.text("longName"),
                "use": s.text("objectType"),
                "area": area,
                "why": prisms.err().map(|e| e.to_string()),
            })
        })
        .collect();
    let walls: Vec<Value> = (b.of_class("Wall").map(|r| b.at(r)))
        .map(|w| {
            let straight = b.straight(&w);
            let size = straight.as_ref().ok().map(|s| s.size());
            json!({
                "globalId": w.text("globalId"),
                "number": w.number,
                "name": w.text("name"),
                "length": size.map(|s| mm(s.0)),
                "thickness": size.map(|s| mm(s.1)),
                "why": straight.err().map(|e| e.to_string()),
            })
        })
        .collect();
    let mut fills = Vec::new();
    for class in ["Window", "Door"] {
        for e in b.of_class(class).map(|r| b.at(r)) {
            fills.push(fill(b, &e, &units, &mm));
        }
    }
    Ok(json!({
        "version": b.schema,
        "millimetresPerUnit": units.metres * 1000.0,
        "spaces": spaces,
        "walls": walls,
        "fills": fills,
        "kept": kept(b),
    }))
}

fn fill(b: &Building, e: &Record, units: &Units, mm: &dyn Fn(f64) -> f64) -> Value {
    let mut out = json!({
        "globalId": e.text("globalId"),
        "number": e.number,
        "kind": e.class,
        "name": e.text("name"),
        "drawing": drawing(b, e),
    });
    if e.class == "Door" {
        out["swing"] = swing(b, e).into();
    }
    match b.hole(e, units) {
        Ok(h) => {
            out["opening"] = h.opening.text("globalId").into();
            out["wall"] = h.wall.as_ref().and_then(|w| w.text("globalId")).into();
            out["width"] = mm(h.width.1 - h.width.0).into();
            out["height"] = mm(h.height.1 - h.height.0).into();
            out["bottom"] = mm(h.height.0).into();
        }
        Err(why) => out["why"] = why.to_string().into(),
    }
    out
}

/// How the body of a window or a door is drawn: `box`, `shared`, or the kinds of its
/// parts.
fn drawing(b: &Building, e: &Record) -> Value {
    let Ok(all) = b.representations(e) else {
        return Value::Null;
    };
    let items: Vec<String> = (all.iter().filter(|r| is_body(r)))
        .flat_map(|r| r.list("items"))
        .collect();
    let mut kinds: Vec<String> = items.iter().map(|i| b.kind(i)).collect();
    kinds.sort();
    kinds.dedup();
    match (items.len(), kinds.join(", ").as_str()) {
        (0, _) => Value::Null,
        (1, "IFCEXTRUDEDAREASOLID") => "one body".into(),
        (_, "IFCMAPPEDITEM") => "shared".into(),
        (_, other) => other.into(),
    }
}
