//! Edits of a building in its own IFC file: a space renamed or given another use, a window or
//! a door made wider, higher or lower, a door's swing. Only the records that
//! say so are written anew; every other byte stays. What depends on a change and was
//! not changed with it is told. An edit that cannot be made exactly is refused, in
//! words.
//!
//! The format is data: a metamodel (`metamodels/building.tuml`), a grammar of
//! STEP files, and the kinds of records of each version of IFC (`grammars/`), read by
//! `qedra-records`. What is asked and told is data too (`metamodels/edits.tuml`). The
//! geometry is code, here: where a thing stands and how large it is takes
//! products and square roots, which qed's transformations do not have, and
//! this package needs so little of it that a library of geometry would be the
//! larger risk.
//!
//! IFC and buildingSMART are trademarks of buildingSMART International; this package
//! is no work of theirs.

use std::collections::BTreeSet;

use qed_model::conform::Metamodel;
use serde_json::{Map, Value, json};

mod beside;
mod building;
mod closing;
mod doors;
mod draft;
mod follow;
pub mod format;
mod geometry;
mod identity;
mod look;
mod number;
mod openings;
mod plates;
mod reach;
mod rooms;
mod spaces;
mod split;
mod stretch;
mod touching;
mod units;
mod walls;

pub use building::{Building, Choice, Refused};
pub use look::look;

use building::{Done, refuse};
use draft::{Draft, Uncertain};
use number::Decimal;
use openings::{Drawing, Hole, Move};
use reach::Shared;
use units::Units;
use walls::Asked;

/// The name of the package.
pub const NAME: &str = "qedra-ifc";
/// The form of a report.
pub const REPORT: &str = "qedra.ifc.report.v1";

/// A file edited, and what was done to it.
#[derive(Debug, Clone)]
pub struct Edited {
    pub building: Building,
    /// An instance of `Report` (`metamodels/edits.tuml`).
    pub report: Value,
}

/// Edits the file in `data` as `change` says, an instance of `Change`
/// (`metamodels/edits.tuml`); or every reason why not.
pub fn edit(data: &[u8], change: &Value) -> Result<Edited, Refused> {
    let model = format::model(format::EDITS)?;
    let change = Metamodel::new(&model)
        .object_at("Change", change, "edits")
        .map_err(|e| {
            Refused::of(vec![format!(
                "the change is not written as it should be: {e}"
            )])
        })?;
    let first = Building::read(data)?;
    let mut now = first.clone();
    let (mut done, mut uncertain) = (Vec::new(), Vec::<Uncertain>::new());
    let mut touched = BTreeSet::new();
    let mut added: Vec<(String, Option<String>)> = Vec::new();
    let edits = change["edits"].as_array().cloned().unwrap_or_default();
    for (i, e) in edits.iter().enumerate() {
        let ones = steps(&now, e).map_err(|r| match edits.len() {
            1 => r,
            _ => Refused {
                reasons: (r.reasons.iter())
                    .map(|w| format!("edit {}: {w}", i + 1))
                    .collect(),
                choices: r.choices,
            },
        })?;
        for one in ones {
            done.push(one.done);
            for u in one.uncertain {
                if !uncertain.contains(&u) {
                    uncertain.push(u);
                }
            }
            touched.extend(one.changed);
            added.extend(one.added);
            now = one.building;
        }
    }
    let mut changed: Vec<(usize, Value)> = Vec::new();
    for n in &touched {
        let Some(place) = first.document.find(n) else {
            continue;
        };
        let (old, new) = (written(&first, n), written(&now, n));
        if old != new {
            changed.push((place, json!({"number": n, "oldText": old, "newText": new})));
        }
    }
    changed.sort_by_key(|c| c.0);
    let report = json!({
        "format": REPORT,
        "version": first.schema,
        "done": done,
        "changed": changed.into_iter().map(|c| c.1).collect::<Vec<_>>(),
        "added": added.iter().map(|(n, of)| json!({
            "number": n, "text": written(&now, n), "copyOf": of,
        })).collect::<Vec<_>>(),
        "uncertain": uncertain.iter().map(|u| json!({
            "number": u.number,
            "type": now.kind(&u.number),
            "globalId": who(&now, &u.number, "globalId"),
            "name": who(&now, &u.number, "name"),
            "why": u.why,
        })).collect::<Vec<_>>(),
        "kept": look::kept(&first),
    });
    Ok(Edited {
        building: now,
        report,
    })
}

/// What a record is called by, whatever its kind.
fn who(b: &Building, number: &str, field: &str) -> Option<String> {
    let r = b.find(number)?;
    let own = r.text(field).map(String::from);
    own.or_else(|| {
        let product = b.product(b.document.find(number)?)?;
        product.text(field).map(String::from)
    })
}

fn written(b: &Building, number: &str) -> String {
    let place = b.document.find(number);
    place.map_or(String::new(), |p| {
        b.document.text()[b.document.span(p)].to_string()
    })
}

/// One edit made.
struct Step {
    building: Building,
    done: Value,
    changed: Vec<String>,
    added: Vec<(String, Option<String>)>,
    uncertain: Vec<Uncertain>,
}

fn drawing(fields: &Map<String, Value>) -> Drawing {
    match fields.get("drawing").and_then(Value::as_str) {
        Some("Stretch") => Drawing::Stretch,
        Some("Leave") => Drawing::Leave,
        _ => Drawing::Refuse,
    }
}

/// What an edit does, one step or more: a move of a stretch of a wall is the wall cut where the
/// stretch begins and ends, and the stretch moved as a wall of its own.
fn steps(b: &Building, edit: &Value) -> Done<Vec<Step>> {
    let stretch = edit
        .get("MoveWall")
        .filter(|f| f.get("stretchOnly") == Some(&Value::Bool(true)));
    let Some(fields) = stretch else {
        return Ok(vec![step(b, edit)?]);
    };
    let text = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default();
    let wall = b.named(text("wall"), &["Wall"])?;
    let room = b.named(text("toward"), &["Space"])?;
    let units = b.units()?;
    let from = match fields.get("awayFrom").and_then(Value::as_str) {
        Some(n) => Some(b.named(n, &["Space"])?),
        None => None,
    };
    let cuts = b.stretch_cuts(&wall, &room, from.as_ref(), &units)?;
    let mut out: Vec<Step> = Vec::new();
    let (mut whole, mut at_before) = (wall.said("globalId").to_string(), 0);
    let mut stretch_id = wall.said("globalId").to_string();
    for (k, at) in cuts.at.iter().enumerate() {
        let now = out.last().map_or(b, |s| &s.building);
        let cut = json!({"SplitWall": {"wall": whole, "atMm": at - at_before}});
        let one = step(now, &cut)?;
        let second = one.done["newFacts"]
            .as_array()
            .and_then(|f| f.iter().find(|f| f["name"] == "second part"))
            .and_then(|f| f["value"].as_str())
            .unwrap_or_default()
            .to_string();
        out.push(one);
        at_before = *at;
        whole = second.clone();
        if cuts.part == k + 1 {
            stretch_id = second;
        }
    }
    let now = out.last().map_or(b, |s| &s.building);
    let mut one = fields.clone();
    if let Some(o) = one.as_object_mut() {
        o.insert("wall".into(), json!(stretch_id));
        o.remove("stretchOnly");
        o.insert("afterCut".into(), json!(true));
    }
    let before = now
        .straight(&now.named(&stretch_id, &["Wall"])?)?
        .plan
        .across;
    out.push(step(now, &json!({"MoveWall": one}))?);
    // Where it moved farther than the wall is thick and no wall across closes the gap, the
    // end of the wall in line is made wider to reach it.
    let moved = out.last().map_or(b, |s| &s.building);
    let stretch = moved.named(&stretch_id, &["Wall"])?;
    let across = moved.straight(&stretch)?.across;
    for gap in moved.gaps(&stretch, before, &units)? {
        let now = out.last().map_or(b, |s| &s.building);
        let neighbour = now.get(&gap.neighbour.number)?;
        let s = now.straight(&neighbour)?;
        let from_start = |x: f64| now.from_start(&neighbour, &s, x, &units);
        // The piece is as long as the wall is thick, or as long as there is no hole.
        let mm = 0.001 / units.metres;
        let free = now.free_run(&neighbour, &s, gap.at, gap.away)?;
        if free < walls::LEAST * mm {
            return refuse(format!(
                "to close the step left by the move, a piece of the {} is needed at the cut, and a window or door of it begins less than {} mm from the cut",
                neighbour.called(),
                walls::LEAST
            ));
        }
        let at = from_start(gap.at + gap.away * gap.thick.min(free))?;
        let cut = json!({"SplitWall": {"wall": neighbour.said("globalId"), "atMm": at}});
        let one = step(now, &cut).map_err(|r| {
            Refused::of(
                (r.reasons.iter())
                    .map(|w| format!("to close the step left by the move: {w}"))
                    .collect(),
            )
        })?;
        let second = one.done["newFacts"]
            .as_array()
            .and_then(|f| f.iter().find(|f| f["name"] == "second part"))
            .and_then(|f| f["value"].as_str())
            .unwrap_or_default()
            .to_string();
        out.push(one);
        let now = out.last().map_or(b, |s| &s.building);
        // The piece is the part of the two that lies at the cut.
        let near = |id: &str| -> Done<bool> {
            let r = now.named(id, &["Wall"])?;
            let p = now.straight(&r)?.plan.along;
            Ok((p.0 - gap.at).abs().min((p.1 - gap.at).abs()) <= gap.thick * 0.01)
        };
        let piece = if near(&second)? {
            second
        } else {
            neighbour.said("globalId").to_string()
        };
        let mm = units.mm(gap.moved).round() as i64;
        let grow = json!({"ExtendWall": {"wall": piece, "byMm": mm, "across": across}});
        out.push(step(now, &grow)?);
    }
    Ok(out)
}

fn step(b: &Building, edit: &Value) -> Done<Step> {
    let one = edit.as_object().and_then(|o| o.iter().next());
    let Some((kind, Value::Object(fields))) = one else {
        return refuse("an edit stands under the name of its kind");
    };
    let text = |name: &str| fields.get(name).and_then(Value::as_str);
    let by = fields
        .get("byMm")
        .and_then(Value::as_i64)
        .unwrap_or_default();
    let mut draft = Draft::new(b, &edit.to_string());
    let mut wall = None;
    let mut cutting = None;
    let (thing, said, resized) = match kind.as_str() {
        "RenameSpace" => {
            let s = b.named(text("space").unwrap_or_default(), &["Space"])?;
            draft.rename(&s, text("name"), text("longName"))?;
            let said = format!("the {} renamed", s.called());
            (s, said, None)
        }
        "UseSpace" => {
            let s = b.named(text("space").unwrap_or_default(), &["Space"])?;
            let to = text("use").unwrap_or_default();
            draft.use_as(&s, to, text("property"))?;
            let said = format!("the {} used as {to}", s.called());
            (s, said, None)
        }
        "SwingDoor" => {
            let d = b.named(text("door").unwrap_or_default(), &["Door"])?;
            let to = text("swing").unwrap_or_default();
            draft.swing(&d, to)?;
            let said = format!("the {} opens {to}", d.called());
            (d, said, None)
        }
        "Widen" | "RaiseSill" | "RaiseHead" => {
            let who = text("element").or(text("window")).unwrap_or_default();
            let e = b.named(who, &["Window", "Door"])?;
            if kind == "RaiseSill" && e.class != "Window" {
                return refuse(format!(
                    "the {} stands on the floor: only a window has a sill",
                    e.called()
                ));
            }
            if by == 0 {
                return refuse("a change of 0 mm changes nothing");
            }
            let units = b.units()?;
            let hole = b.hole(&e, &units)?;
            let d = units.of_mm(by)?;
            let zero = Decimal::ZERO;
            let (from, to, upwards) = match (kind.as_str(), text("about")) {
                ("Widen", Some("Start")) => (zero, d, false),
                ("Widen", Some("End")) => (d.negative(), zero, false),
                ("Widen", _) => match d.half() {
                    Some(h) => (h.negative(), h, false),
                    None => return refuse(format!("{by} mm cannot be halved in this file")),
                },
                ("RaiseSill", _) => (d, zero, true),
                _ => (zero, d, true),
            };
            let one = Move { from, to, upwards };
            draft.resize(&hole, one, drawing(fields), &units)?;
            draft.beside_hole(&hole, one, &units, &Shared::default())?;
            let what = match (kind.as_str(), by > 0) {
                ("Widen", true) => "wider",
                ("Widen", false) => "narrower",
                ("RaiseSill", true) => "with its sill higher",
                ("RaiseSill", false) => "with its sill lower",
                (_, true) => "with its head higher",
                (_, false) => "with its head lower",
            };
            let said = format!("the {} made {what} by {} mm", e.called(), by.abs());
            (e, said, Some((hole, one, units)))
        }
        "MoveWall" => {
            let w = b.named(text("wall").unwrap_or_default(), &["Wall"])?;
            let room = b.named(text("toward").unwrap_or_default(), &["Space"])?;
            let units = b.units()?;
            let d = units.of_mm(by)?;
            let away_from = text("awayFrom")
                .map(|n| b.named(n, &["Space"]))
                .transpose()?;
            let meant = |name: &str| fields.get(name) == Some(&Value::Bool(true));
            let asked = Asked {
                toward: room.clone(),
                away_from,
                whole: meant("wholeWall"),
                outer: meant("outerWall"),
                stretch: meant("afterCut"),
            };
            let shared = Shared::default();
            let (moving, far) = b.moving(&w, &asked, d.value(), &units, &shared)?;
            let d = if far < 0.0 { d.negative() } else { d };
            draft.move_wall(&moving, d, &units)?;
            draft.beside_wall(&moving, far, &units, &shared)?;
            wall = Some((moving, far, units));
            let said = format!(
                "the {} moved by {by} mm towards the {}",
                w.called(),
                room.called()
            );
            (w, said, None)
        }
        "ExtendWall" => {
            // Made by a move of a stretch, not asked for: the piece of a wall in line that
            // closes the step the stretch left.
            let w = b.named(text("wall").unwrap_or_default(), &["Wall"])?;
            let units = b.units()?;
            let d = units.of_mm(by)?;
            // Across the stretch that moved: a short piece is thicker than it is long.
            let across: Vec<f64> = fields
                .get("across")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            let [x, y, z] = across[..] else {
                return refuse("the way across the stretch is not given");
            };
            draft.grow_across(&w, [x, y, z], d)?;
            let said = format!(
                "the {} made {by} mm wider, to meet the stretch that moved",
                w.called()
            );
            (w, said, None)
        }
        "SplitWall" => {
            let w = b.named(text("wall").unwrap_or_default(), &["Wall"])?;
            let at = fields
                .get("atMm")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            let units = b.units()?;
            let cut = b.splitting(&w, at, &units)?;
            let new = draft.split_wall(&cut, &units)?;
            let said = format!("the {} cut in two, {at} mm from its start", w.called());
            cutting = Some((cut, new, units));
            (w, said, None)
        }
        other => return refuse(format!("{other} is no edit that is known here")),
    };
    let edits = draft.edits();
    let changed: Vec<String> = edits.set.keys().cloned().collect();
    let new = b.document.edit(&edits).map_err(Refused::of)?;
    let mut after = b.clone();
    after.document = new.document;
    if let Some((hole, one, units)) = &resized {
        measured_as_asked(&after, hole, one, units)?;
    }
    if let Some((moving, far, units)) = &wall
        && !moving.came_out(&after, *far, units)?
    {
        return refuse(format!(
            "the {} would not come out as asked: nothing was changed. This is a fault of {NAME}",
            thing.called()
        ));
    }
    if let Some((cut, new, units)) = &cutting
        && !cut.came_out(&after, new, units)?
    {
        return refuse(format!(
            "the {} would not come out as asked: nothing was changed. This is a fault of {NAME}",
            thing.called()
        ));
    }
    let before = facts(b, &thing.number, resized.as_ref().map(|r| &r.2));
    let mut later = facts(&after, &thing.number, resized.as_ref().map(|r| &r.2));
    if let Some((_, new, _)) = &cutting {
        let id = after.find(new).map(|r| r.said("globalId").to_string());
        later.push(json!({"name": "second part", "value": id.unwrap_or_default()}));
    }
    Ok(Step {
        done: json!({
            "said": said,
            "number": thing.number,
            "globalId": thing.said("globalId"),
            "oldFacts": before,
            "newFacts": later,
        }),
        changed,
        added: draft.added(),
        uncertain: draft.uncertain,
        building: after,
    })
}

/// Measures the hole again in the file edited: an edit whose result is not what
/// was asked is no edit.
fn measured_as_asked(after: &Building, old: &Hole, by: &Move, units: &Units) -> Done<()> {
    let element = after.get(&old.element.number)?;
    let new = after.hole(&element, units)?;
    let moved = |a: (f64, f64), ends: Option<&Move>| match ends {
        Some(m) => (a.0 + m.from.value(), a.1 + m.to.value()),
        None => a,
    };
    let asked = [
        (moved(old.width, (!by.upwards).then_some(by)), new.width),
        (moved(old.height, by.upwards.then_some(by)), new.height),
        (old.depth, new.depth),
    ];
    // A thousandth of a millimetre, or what the numbers of the file can tell.
    let far = |a: f64, b: f64| units.mm((a - b).abs()) > 1e-3 && (a - b).abs() > a.abs() * 1e-12;
    match asked.iter().any(|(a, b)| far(a.0, b.0) || far(a.1, b.1)) {
        false => Ok(()),
        true => refuse(format!(
            "the {} would not come out as asked: nothing was changed. This is a fault of {NAME}",
            old.element.called()
        )),
    }
}

/// What is said of a thing before and after an edit.
fn facts(b: &Building, number: &str, units: Option<&Units>) -> Vec<Value> {
    let Some(r) = b.find(number) else {
        return Vec::new();
    };
    let fact = |name: &str, value: String| json!({"name": name, "value": value});
    let mut out = Vec::new();
    if r.class == "Space" {
        for (field, name) in [
            ("name", "name"),
            ("longName", "long name"),
            ("objectType", "use"),
        ] {
            out.push(fact(name, r.said(field).to_string()));
        }
    }
    if let Some(units) = units
        && let Ok(h) = b.hole(&r, units)
    {
        out.push(fact("width in mm", units.said(h.width.1 - h.width.0)));
        out.push(fact("height in mm", units.said(h.height.1 - h.height.0)));
        out.push(fact("lower edge in mm", units.said(h.height.0)));
        let middle = (h.width.0 + h.width.1) / 2.0;
        out.push(fact("middle along the wall in mm", units.said(middle)));
    }
    if r.class == "Door" && units.is_none() {
        out.push(fact("swing", look::swing(b, &r).unwrap_or_default()));
    }
    out
}

#[cfg(test)]
mod tests;
