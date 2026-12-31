//! A window or a door made wider, higher or lower, with the hole it is in: the
//! numbers that say the size of each, wherever the file writes them.

use serde_json::{Value, json};

use crate::building::{Building, Done, Record, ask, refuse};
use crate::draft::Draft;
use crate::geometry::{Body, Frame, Prism, Profile, Solid, Vector, along, dot, is_body, parallel};
use crate::number::{Decimal, added};
use crate::units::Units;

pub const UP: Vector = [0.0, 0.0, 1.0];
/// A hole and what fills it are at least so large, in millimetres.
const LEAST: f64 = 10.0;

/// What to do with a drawing that has no number for its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawing {
    Refuse,
    Stretch,
    Leave,
}

/// A window or a door in the hole of a wall, measured in the world.
#[derive(Debug, Clone)]
pub struct Hole {
    pub element: Record,
    pub opening: Record,
    pub wall: Option<Record>,
    /// The body of the wall; or why it is not measured.
    pub prisms: Result<Vec<Prism>, String>,
    representation: String,
    /// The body of the hole, with the box that holds all its bodies where it has several.
    pub body: Body,
    /// The other bodies of a hole drawn as several: the same rectangle, from one plane the
    /// other way.
    pub more: Vec<Body>,
    /// A unit vector along the wall, the way its placement's x axis goes.
    pub wide: Vector,
    /// From where to where the hole goes along the wall, upwards, and through.
    pub width: (f64, f64),
    pub height: (f64, f64),
    pub depth: (f64, f64),
}

pub fn length(x: (f64, f64)) -> f64 {
    x.1 - x.0
}

pub fn overlap(a: (f64, f64), b: (f64, f64), slack: f64) -> bool {
    a.0 < b.1 - slack && b.0 < a.1 - slack
}

/// The stretches of the prisms along a line, those that touch joined.
pub fn stretches(prisms: &[Prism], through: Vector, way: Vector, slack: f64) -> Vec<(f64, f64)> {
    let mut all: Vec<(f64, f64)> = prisms
        .iter()
        .flat_map(|p| p.stretches(through, way))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in all {
        match out.last_mut() {
            Some(last) if s.0 <= last.1 + slack => last.1 = last.1.max(s.1),
            _ => out.push(s),
        }
    }
    out
}

impl Building {
    /// The one box a hole is drawn as; or, where it is drawn as several that make one box (the
    /// same rectangle extruded from one plane each way), the first, with the box of all of
    /// them, and the others.
    fn hole_body(&self, opening: &Record) -> Done<(String, Body, Vec<Body>)> {
        let frame = self.placement(opening.text("placement"))?;
        let all = self.representations(opening)?;
        let items: Vec<(String, String)> = all
            .iter()
            .filter(|r| is_body(r))
            .flat_map(|r| r.list("items").into_iter().map(|i| (r.number.clone(), i)))
            .collect();
        match items.as_slice() {
            [(r, item)] if self.get(item)?.class == "Extrusion" => {
                Ok((r.clone(), self.body(item, frame)?, Vec::new()))
            }
            [(_, item)] => refuse(format!(
                "the hole {} is drawn as an {}: only a box, a rectangle moved straight, is made larger or smaller",
                opening.number,
                self.kind(item)
            )),
            [] => refuse(format!("the hole {} has no body", opening.number)),
            many => {
                let same = many.iter().all(|(r, _)| *r == many[0].0);
                let boxes = many
                    .iter()
                    .all(|(_, i)| self.get(i).is_ok_and(|e| e.class == "Extrusion"));
                let bodies: Option<Vec<Body>> = (same && boxes)
                    .then(|| many.iter().map(|(_, i)| self.body(i, frame).ok()).collect())
                    .flatten();
                match bodies.and_then(one_box) {
                    Some((first, rest)) => Ok((many[0].0.clone(), first, rest)),
                    None => refuse(format!(
                        "the hole {} is drawn as {} bodies, not as one box",
                        opening.number,
                        many.len()
                    )),
                }
            }
        }
    }

    /// The hole that a window or a door fills.
    pub fn hole(&self, element: &Record, units: &Units) -> Done<Hole> {
        let who = element.called();
        let opening = match self
            .relations(&element.number, "Fills", "element")
            .as_slice()
        {
            [one] => self.expect(one.said("opening"), "Opening")?,
            [] => return refuse(format!("the {who} fills no opening of a wall")),
            _ => return refuse(format!("the {who} fills several openings")),
        };
        let fills = self.relations(&opening.number, "Fills", "opening");
        if fills.len() > 1 {
            return refuse(format!(
                "the hole {} of the {who} holds {} things: only one that holds one is changed",
                opening.number,
                fills.len()
            ));
        }
        let (representation, body, more) = self.hole_body(&opening)?;
        let voids = self.relations(&opening.number, "Voids", "opening");
        let host = match voids.as_slice() {
            [one] => self.get(one.said("element"))?,
            [] => return refuse(format!("the hole {} is cut out of nothing", opening.number)),
            _ => {
                return refuse(format!(
                    "the hole {} is cut out of several things",
                    opening.number
                ));
            }
        };
        let (wall, prisms) = match host.class.as_str() {
            "Wall" => {
                let prisms = self.prisms(&host).map_err(|e| e.to_string());
                (Some(host), prisms)
            }
            _ => {
                let kind = self.kind(&host.number);
                if ["IFCSLAB", "IFCROOF"].iter().any(|k| kind.starts_with(k)) {
                    return refuse(format!(
                        "the {who} is in {}, an {kind}: only those of walls are made larger or smaller",
                        host.number
                    ));
                }
                (
                    None,
                    Err(format!("the hole is in {}, an {kind}", host.number)),
                )
            }
        };
        let solid = body.solid;
        let Some((bottom, top, up)) = solid.extent(UP) else {
            return refuse(format!(
                "the hole {} does not stand upright",
                opening.number
            ));
        };
        let sides = [(up + 1) % 3, (up + 2) % 3];
        let slack = 0.001 / units.metres;
        let measured = |k: usize| solid.extent(solid.axes[k]).map(|e| (e.0, e.1));
        let extents = sides.map(|k| measured(k).unwrap_or_default());
        // Through the wall: the way the wall ends inside the hole.
        let through = |i: usize| -> bool {
            let Ok(prisms) = &prisms else { return false };
            let all = stretches(prisms, solid.middle(), solid.axes[sides[i]], slack);
            let mut near = all
                .iter()
                .filter(|s| overlap(**s, extents[i], slack))
                .peekable();
            near.peek().is_some()
                && near.all(|s| s.0 >= extents[i].0 - slack && s.1 <= extents[i].1 + slack)
        };
        let said = (element.text("overallWidth").and_then(Decimal::read)).map(Decimal::value);
        let as_said =
            |i: usize| said.is_some_and(|w| (length(extents[i]) - w).abs() <= w.abs() * 0.01);
        let wide = match ([through(0), through(1)], [as_said(0), as_said(1)]) {
            ([true, false], _) | ([false, false], [false, true]) => 1,
            ([false, true], _) | ([false, false], [true, false]) => 0,
            _ => {
                return refuse(format!(
                    "which side of the hole {} is its width cannot be told: neither from its wall nor from the width of the {who}",
                    opening.number
                ));
            }
        };
        // The way the wall's own x axis goes, so that its start is told from its end.
        let frame = match &wall {
            Some(w) => self.placement(w.text("placement"))?,
            None => self.placement(opening.text("placement"))?,
        };
        let mut way = solid.axes[sides[wide]];
        let ahead = [0, 1].map(|i| dot(way, frame.axes[i]));
        let ahead = if ahead[0].abs() > 1e-3 {
            ahead[0]
        } else {
            ahead[1]
        };
        if ahead < 0.0 {
            way = way.map(|x| -x);
        }
        let width = solid.extent(way).map(|e| (e.0, e.1)).unwrap_or_default();
        Ok(Hole {
            element: element.clone(),
            opening,
            wall,
            prisms,
            representation,
            wide: way,
            width,
            height: (bottom, top),
            depth: extents[1 - wide],
            body,
            more,
        })
    }

    /// The other holes of a wall, and those that are not measured.
    pub fn neighbours(&self, wall: &Record, hole: &str) -> (Vec<(String, Solid)>, Vec<String>) {
        let (mut boxes, mut unknown) = (Vec::new(), Vec::new());
        for v in self.relations(&wall.number, "Voids", "element") {
            let n = v.said("opening");
            if n == hole {
                continue;
            }
            let body = self.expect(n, "Opening").and_then(|o| self.hole_body(&o));
            match body {
                Ok((_, body, _)) => boxes.push((n.to_string(), body.solid)),
                Err(_) => unknown.push(n.to_string()),
            }
        }
        (boxes, unknown)
    }
}

/// How far the two ends of a hole move, along the wall or upwards.
#[derive(Debug, Clone, Copy)]
pub struct Move {
    pub from: Decimal,
    pub to: Decimal,
    pub upwards: bool,
}

impl Move {
    pub fn difference(&self) -> Done<Decimal> {
        sum(self.to, self.from.negative())
    }
}

pub fn sum(a: Decimal, b: Decimal) -> Done<Decimal> {
    a.plus(b).ok_or_else(|| {
        "a number of the file has too many digits"
            .to_string()
            .into()
    })
}

/// `text` with `by` added.
pub fn more(text: &str, by: Decimal) -> Done<String> {
    added(text, by)
        .ok_or_else(|| format!("the number {text} is not one that can be changed").into())
}

/// `way` × `by` for one coordinate.
fn part(way: f64, by: Decimal) -> Done<Decimal> {
    Decimal::near(way).and_then(|w| w.times(by)).ok_or_else(|| {
        "a number of the file has too many digits"
            .to_string()
            .into()
    })
}

/// The corners that a move adds to the sides of an outline that run past the wall.
pub struct Notching<'a> {
    /// The corners of the outline that go, by their place in it.
    pub moved: &'a [usize],
    /// The clips over the extrusion, from the outside in, which edit it in place of the room.
    pub clips: &'a [String],
    pub notches: &'a [crate::walls::Notch],
    /// The corners of the outline, in the world.
    pub world: &'a [Vector],
    /// The way along the wall, in the world and in the plane of the outline.
    pub along: Vector,
    pub plane_along: &'a [f64],
}

impl Draft<'_> {
    /// Moves a point by `by` along `way`.
    fn shift(&mut self, point: &str, way: &[f64], by: Decimal) -> Done<()> {
        let mut all = self.get(point)?.list("coordinates");
        for (text, w) in all.iter_mut().zip(way) {
            *text = more(text, part(*w, by)?)?;
        }
        self.set(point, "coordinates", all.into());
        Ok(())
    }

    /// Moves the origin of the axes that `holder` refers to, or gives it some
    /// when it has none.
    pub fn shift_axes(&mut self, holder: &str, way: &[f64], by: Decimal) -> Done<()> {
        if let Some(axes) = self.get(holder)?.text("axes").map(String::from) {
            let axes = self.own(holder, &axes)?;
            let point = self.get(&axes)?.said("location").to_string();
            let point = self.own(&axes, &point)?;
            return self.shift(&point, way, by);
        }
        let zero = vec!["0."; way.len()];
        let point = self.make("Point", json!({"coordinates": zero}))?;
        self.shift(&point, way, by)?;
        let class = if way.len() == 2 { "FlatAxes" } else { "Axes" };
        let axes = self.make(class, json!({"location": point}))?;
        self.set(holder, "axes", axes.into());
        Ok(())
    }

    /// Moves the two ends of a box along its axis `k`: `ends` are how far
    /// each goes, in the direction of that axis.
    pub fn reshape(
        &mut self,
        thing: &Record,
        representation: &str,
        body: &Body,
        k: usize,
        ends: (Decimal, Decimal),
    ) -> Done<()> {
        let b = self.building;
        let shape = self.own(&thing.number, thing.said("shape"))?;
        let representation = self.own(&shape, representation)?;
        let extrusion = self.own(&representation, &body.extrusion)?;
        let longer = sum(ends.1, ends.0.negative())?;
        if k == 2 {
            let depth = more(self.get(&extrusion)?.said("depth"), longer)?;
            self.set(&extrusion, "depth", depth.into());
            if !ends.0.is_zero() {
                self.shift_axes(&extrusion, &body.direction, ends.0)?;
            }
            return Ok(());
        }
        let profile = self.own(&extrusion, &body.profile)?;
        let way = body.flat[k];
        match &body.by {
            Profile::Rectangle { .. } => {
                let field = ["xSize", "ySize"][k];
                let size = more(self.get(&profile)?.said(field), longer)?;
                self.set(&profile, field, size.into());
                let middle = sum(ends.0, ends.1)?.half();
                let Some(middle) = middle else {
                    return refuse("a number of the file has too many digits");
                };
                if !middle.is_zero() {
                    self.shift_axes(&profile, &way, middle)?;
                }
            }
            Profile::Corners { curve, points } => {
                let corners = b.outline(&b.get(&body.profile)?)?.1;
                let curve = self.own(&profile, curve)?;
                let mut done: Vec<&str> = Vec::new();
                for (n, corner) in points.iter().zip(&corners) {
                    let by = end(corner, &corners, way, ends);
                    if done.contains(&n.as_str()) || by.is_zero() {
                        continue;
                    }
                    done.push(n);
                    let point = self.own(&curve, n)?;
                    self.shift(&point, &way, by)?;
                }
            }
            Profile::List { curve, list } => {
                let corners = b.outline(&b.get(&body.profile)?)?.1;
                let curve = self.own(&profile, curve)?;
                let list = self.own(&curve, list)?;
                let mut points = self.get(&list)?.fields["points"].clone();
                for (i, corner) in corners.iter().enumerate() {
                    let by = end(corner, &corners, way, ends);
                    for (j, w) in way.iter().enumerate() {
                        let place = &mut points[i]["coordinates"][j];
                        *place = more(place.as_str().unwrap_or_default(), part(*w, by)?)?.into();
                    }
                }
                self.set(&list, "points", points);
            }
        }
        Ok(())
    }

    /// Moves some corners of an outline by `by` along `way`, in its plane; the corners that
    /// `notching` adds to its sides are put in first, those of them that go moved with the
    /// others.
    pub fn shift_corners(
        &mut self,
        thing: &Record,
        representation: &str,
        extrusion: &Record,
        notching: &Notching,
        way: &[f64],
        by: Decimal,
    ) -> Done<()> {
        let b = self.building;
        let corners = notching.moved;
        let shape = self.own(&thing.number, thing.said("shape"))?;
        let representation = self.own(&shape, representation)?;
        let mut holder = representation;
        for c in notching.clips {
            holder = self.own(&holder, c)?;
        }
        let extrusion_ = self.own(&holder, &extrusion.number)?;
        let old = b.get(extrusion.said("profile"))?;
        let (written, all) = b.outline(&old)?;
        let profile = self.own(&extrusion_, &old.number)?;
        // The last point may be the first one again.
        let mut moved = corners.to_vec();
        let last = all.len() - 1;
        if corners.contains(&0) && !corners.contains(&last) && all[0] == all[last] {
            moved.push(last);
        }
        match &written {
            Profile::Corners { curve, points } => {
                let curve = self.own(&profile, curve)?;
                let mut names: Vec<&String> = moved.iter().map(|i| &points[*i]).collect();
                names.sort();
                names.dedup();
                for n in names {
                    let point = self.own(&curve, n)?;
                    self.shift(&point, way, by)?;
                }
                if !notching.notches.is_empty() {
                    // The points as they are now, after those shared were copied.
                    let now = self.get(&curve)?.list("points");
                    let mut out: Vec<String> = Vec::new();
                    for (k, name) in now.iter().enumerate() {
                        out.push(name.clone());
                        for n in notching.notches.iter().filter(|n| n.edge == k) {
                            for (u, goes) in &n.points {
                                let new = self.copy(name)?;
                                let goes_now = moved.contains(&k);
                                let dist = u - dot(notching.world[k], notching.along);
                                let Some(dist) = Decimal::near(dist) else {
                                    return refuse("a number of the file has too many digits");
                                };
                                self.shift(&new, notching.plane_along, dist)?;
                                if *goes != goes_now {
                                    let by = if *goes { by } else { by.negative() };
                                    self.shift(&new, way, by)?;
                                }
                                out.push(new);
                            }
                        }
                    }
                    self.set(&curve, "points", out.into());
                }
            }
            Profile::List { curve, list } => {
                let curve = self.own(&profile, curve)?;
                let list = self.own(&curve, list)?;
                let first = self.get(&list)?.fields["points"].clone();
                let mut points = first.clone();
                for i in moved.iter() {
                    for (j, w) in way.iter().enumerate() {
                        let place = &mut points[*i]["coordinates"][j];
                        *place = more(place.as_str().unwrap_or_default(), part(*w, by)?)?.into();
                    }
                }
                if !notching.notches.is_empty() {
                    let mut out: Vec<Value> = Vec::new();
                    for (k, point) in points
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .enumerate()
                    {
                        out.push(point.clone());
                        for n in notching.notches.iter().filter(|n| n.edge == k) {
                            for (u, goes) in &n.points {
                                let mut new = first[k].clone();
                                let dist = u - dot(notching.world[k], notching.along);
                                let Some(dist) = Decimal::near(dist) else {
                                    return refuse("a number of the file has too many digits");
                                };
                                for (j, w) in notching.plane_along.iter().enumerate() {
                                    let place = &mut new["coordinates"][j];
                                    *place =
                                        more(place.as_str().unwrap_or_default(), part(*w, dist)?)?
                                            .into();
                                }
                                if *goes {
                                    for (j, w) in way.iter().enumerate() {
                                        let place = &mut new["coordinates"][j];
                                        *place = more(
                                            place.as_str().unwrap_or_default(),
                                            part(*w, by)?,
                                        )?
                                        .into();
                                    }
                                }
                                out.push(new);
                            }
                        }
                    }
                    points = out.into();
                }
                self.set(&list, "points", points);
            }
            Profile::Rectangle { .. } => return refuse("a rectangle has no corners of its own"),
        }
        Ok(())
    }

    /// Stretches a shared drawing where it is put: along `way`, a direction of the
    /// world, what was from `old.0` to `old.1` goes from `new.0` to `new.1`.
    fn stretch(
        &mut self,
        thing: &Record,
        representation: &Record,
        item: &Record,
        frame: Frame,
        (way, old, new): (Vector, (f64, f64), (f64, f64)),
    ) -> Done<()> {
        let b = self.building;
        let t = b.get(item.said("target"))?;
        if t.class != "Transform" {
            return refuse(format!(
                "the shared drawing of the {} is put in place by an {}",
                thing.called(),
                b.kind(&t.number)
            ));
        }
        let of = |name: &str| t.text(name).map(|n| b.direction(n)).transpose();
        let (x, y, z) = (of("xAxis")?, of("yAxis")?, of("zAxis")?);
        let axes = match (x, y, z) {
            (None, None, None) => crate::geometry::WORLD.axes,
            (Some(x), Some(y), z) => [x, y, z.unwrap_or(crate::geometry::cross(x, y))],
            _ => {
                return refuse(format!(
                    "the axes of the shared drawing of the {} are only partly written",
                    thing.called()
                ));
            }
        };
        let local = frame.local(way);
        let k = (0..3).find(|k| parallel(axes[*k], local).is_some());
        let square = (0..3).all(|i| {
            parallel(axes[i], axes[(i + 1) % 3]).is_none()
                && dot(axes[i], axes[(i + 1) % 3]).abs() < 1e-6
        });
        let (Some(k), true) = (k, square) else {
            return refuse(format!(
                "the shared drawing of the {} stands aslant to its wall: stretching would skew it",
                thing.called()
            ));
        };
        let factor = length(new) / length(old);
        let origin = b.point(t.said("origin"))?;
        let at = dot(frame.origin, way) + dot(origin, local);
        // Where the origin goes when the stretch is laid over it.
        let moved = new.0 + (at - old.0) * factor - at;
        let one = |name: &str, other: f64| {
            t.text(name)
                .and_then(Decimal::read)
                .map_or(other, Decimal::value)
        };
        let scale = one("scale", 1.0);
        let mut scales = [scale, one("yScale", scale), one("zScale", scale)];
        scales[k] *= factor;
        let written = |x: f64| {
            let d = Decimal::near(x).map(|d| Value::from(d.text(false)));
            d.ok_or_else(|| "a size of the file has too many digits".to_string())
        };
        let shape = self.own(&thing.number, thing.said("shape"))?;
        let representation = self.own(&shape, &representation.number)?;
        let item_ = self.own(&representation, &item.number)?;
        let target = self.own(&item_, &t.number)?;
        // Alike in all directions, as it is when a stretch is undone: said by one.
        let alike = scales.iter().all(|x| (x - scales[0]).abs() <= 1e-12);
        for (i, name) in ["scale", "yScale", "zScale"].iter().enumerate() {
            let value = match alike && i > 0 {
                true => Value::Null,
                false => written(scales[i])?,
            };
            self.set(&target, name, value);
        }
        let mut keyword = "IFCCARTESIANTRANSFORMATIONOPERATOR3D".to_string();
        if !alike {
            keyword += "NONUNIFORM";
        }
        self.set(&target, "keyword", keyword.into());
        let Some(by) = Decimal::near(moved) else {
            return refuse("a size of the file has too many digits");
        };
        if !by.is_zero() {
            let origin = self.own(&target, t.said("origin"))?;
            self.shift(&origin, &local, by)?;
        }
        Ok(())
    }

    /// Makes the hole larger or smaller, and the window or door in it: what is
    /// written, and what cannot be told.
    pub fn resize(&mut self, hole: &Hole, by: Move, drawing: Drawing, units: &Units) -> Done<()> {
        let b = self.building;
        let who = hole.element.called();
        let (old, way) = match by.upwards {
            true => (hole.height, UP),
            false => (hole.width, hole.wide),
        };
        let new = (old.0 + by.from.value(), old.1 + by.to.value());
        let side = if by.upwards { "high" } else { "wide" };
        if units.mm(length(new)) < LEAST {
            return refuse(format!(
                "the {who} would be {} mm {side}: it is {} mm {side} now",
                units.said(length(new)),
                units.said(length(old))
            ));
        }
        self.room(hole, by.upwards, new, units)?;

        // The hole.
        let ends = |s: f64| match s > 0.0 {
            true => (by.from, by.to),
            false => (by.to.negative(), by.from.negative()),
        };
        let solid = hole.body.solid;
        let Some((k, s)) = (0..3).find_map(|k| Some((k, parallel(solid.axes[k], way)?))) else {
            return refuse(format!("the hole of the {who} stands aslant"));
        };
        self.reshape(&hole.opening, &hole.representation, &hole.body, k, ends(s))?;
        // The other bodies of the hole are the same rectangle: each takes the same change.
        for other in &hole.more {
            let Some((k, s)) = (0..3).find_map(|k| Some((k, parallel(other.solid.axes[k], way)?)))
            else {
                return refuse(format!("the hole of the {who} stands aslant"));
            };
            self.reshape(&hole.opening, &hole.representation, other, k, ends(s))?;
        }

        // What fills it.
        let field = if by.upwards {
            "overallHeight"
        } else {
            "overallWidth"
        };
        if let Some(said) = hole.element.text(field) {
            let size = Decimal::read(said).map_or(0.0, Decimal::value);
            if (size - length(old)).abs() > length(old) * 0.2 {
                self.uncertain(
                    &hole.element.number,
                    format!(
                        "it said it was {} mm {side}, and its hole was {}: it now says as much more or less as the hole changed",
                        units.said(size),
                        units.said(length(old))
                    ),
                );
            }
            let fresh = more(said, by.difference()?)?;
            self.set(&hole.element.number, field, fresh.into());
        }
        let frame = b.placement(hole.element.text("placement"))?;
        for r in b.representations(&hole.element)? {
            let done = self.redraw(hole, &r, frame, (way, old, new), &ends, drawing);
            let Err(why) = done else { continue };
            match (is_body(&r), drawing) {
                (true, Drawing::Refuse | Drawing::Stretch) => return Err(why),
                (true, Drawing::Leave) => self.uncertain(
                    &r.number,
                    format!("the drawing of the {who} keeps its old size, as asked"),
                ),
                (false, _) => self.uncertain(
                    &r.number,
                    format!(
                        "'{}' of the {who} is drawn at its old size: {why}",
                        r.said("identifier")
                    ),
                ),
            }
        }
        let size = |w: (f64, f64), h: (f64, f64)| [length(w), length(h), length(hole.depth)];
        let (before, after) = match by.upwards {
            true => (size(hole.width, old), size(hole.width, new)),
            false => (size(old, hole.height), size(new, hole.height)),
        };
        self.follow(hole, by, before, after, units)
    }

    /// One drawing of the thing in the hole, at its new size.
    fn redraw(
        &mut self,
        hole: &Hole,
        r: &Record,
        frame: Frame,
        (way, old, new): (Vector, (f64, f64), (f64, f64)),
        ends: &dyn Fn(f64) -> (Decimal, Decimal),
        drawing: Drawing,
    ) -> Done<()> {
        let b = self.building;
        let who = hole.element.called();
        let items: Done<Vec<Record>> = r.list("items").iter().map(|n| b.get(n)).collect();
        let items = items?;
        if let [one] = items.as_slice()
            && one.class == "Extrusion"
            && let Ok(body) = b.body(&one.number, frame)
            && let Some((from, to, k)) = body.solid.extent(way)
            && (from - old.0).abs().max((to - old.1).abs()) <= length(old) * 0.2
        {
            let s = parallel(body.solid.axes[k], way).unwrap_or(1.0);
            return self.reshape(&hole.element, &r.number, &body, k, ends(s));
        }
        let mapped = !items.is_empty() && items.iter().all(|i| i.class == "Mapped");
        if mapped && drawing == Drawing::Stretch {
            for i in &items {
                self.stretch(&hole.element, r, i, frame, (way, old, new))?;
            }
            return Ok(());
        }
        let mut kinds: Vec<String> = items.iter().map(|i| b.kind(&i.number)).collect();
        kinds.dedup();
        let kinds = kinds.join(", ");
        match mapped {
            true => ask(
                format!(
                    "the {who} is drawn by a shape that its type shares ({kinds}), no number of which is its size: say whether to stretch that drawing (\"Stretch\") or to leave it as it is (\"Leave\")"
                ),
                "drawing",
                &["Stretch", "Leave"],
            ),
            false => ask(
                format!(
                    "the {who} is drawn as {kinds}, no number of which is its size, and which cannot be stretched: say whether to leave that drawing as it is (\"Leave\")"
                ),
                "drawing",
                &["Leave"],
            ),
        }
    }

    /// Whether the wall has room for the hole as it will be.
    fn room(&mut self, hole: &Hole, upwards: bool, new: (f64, f64), units: &Units) -> Done<()> {
        let who = hole.element.called();
        let slack = 0.01 / units.metres / 1000.0;
        let prisms = match &hole.prisms {
            Ok(prisms) => prisms,
            Err(why) => {
                let host = self
                    .building
                    .relations(&hole.opening.number, "Voids", "opening");
                if let Some(v) = host.first() {
                    self.uncertain(
                        v.said("element"),
                        format!("whether it has room for the larger hole was not looked at: {why}"),
                    );
                }
                return Ok(());
            }
        };
        let Some(wall) = &hole.wall else {
            return Ok(());
        };
        // The middle of the wall where the hole is.
        let across = crate::geometry::cross(UP, hole.wide);
        let middle = hole.body.solid.middle();
        let thick = stretches(prisms, middle, across, slack);
        let at = dot(middle, across);
        let depth = hole
            .body
            .solid
            .extent(across)
            .map_or((at, at), |e| (e.0, e.1));
        let inside = thick.iter().find(|s| overlap(**s, depth, slack));
        let middle = inside.map_or(middle, |s| {
            along(
                middle,
                across,
                (s.0.max(depth.0) + s.1.min(depth.1)) / 2.0 - at,
            )
        });
        let limits = match upwards {
            true => {
                let here = prisms
                    .iter()
                    .filter(|p| !p.stretches(middle, hole.wide).is_empty());
                here.map(|p| (p.from, p.to))
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            }
            false => stretches(prisms, middle, hole.wide, slack)
                .into_iter()
                .find(|s| overlap(*s, hole.width, slack)),
        };
        let Some(limits) = limits else {
            return refuse(format!("the hole of the {who} is not inside its wall"));
        };
        let over = (limits.0 - new.0).max(new.1 - limits.1);
        let old = if upwards { hole.height } else { hole.width };
        // A hole may reach out of its wall already: a door's below its foot.
        let before = (limits.0 - old.0).max(old.1 - limits.1).max(0.0);
        if over > before + slack {
            return refuse(format!(
                "the {} has no room for it: the {who} would reach {} mm beyond {}",
                wall.called(),
                units.said(over),
                if upwards {
                    "its top or its foot"
                } else {
                    "its end"
                }
            ));
        }
        if upwards && prisms.iter().any(|p| p.clipped) {
            self.uncertain(
                &wall.number,
                "a part of it is cut away: whether its top is above the new hole everywhere was not looked at",
            );
        }
        let (others, unknown) = self.building.neighbours(wall, &hole.opening.number);
        for (n, solid) in others {
            let (Some(w), Some(h)) = (solid.extent(hole.wide), solid.extent(UP)) else {
                self.uncertain(
                    &n,
                    "whether this hole meets the larger one was not looked at",
                );
                continue;
            };
            let (w, h) = ((w.0, w.1), (h.0, h.1));
            let (mine_w, mine_h) = match upwards {
                true => (hole.width, new),
                false => (new, hole.height),
            };
            let met = overlap(w, hole.width, slack) && overlap(h, hole.height, slack);
            if overlap(w, mine_w, slack) && overlap(h, mine_h, slack) && !met {
                return refuse(format!(
                    "the {} has no room for it: the {who} would meet the hole {n}",
                    wall.called()
                ));
            }
        }
        for n in unknown {
            self.uncertain(
                &n,
                "whether this hole meets the larger one was not looked at: it is no box",
            );
        }
        Ok(())
    }
}

/// How far a corner of a rectangle goes: with the end it is at.
fn end(corner: &Vector, all: &[Vector], way: [f64; 2], ends: (Decimal, Decimal)) -> Decimal {
    let at = |c: &Vector| (c[0] - all[0][0]) * way[0] + (c[1] - all[0][1]) * way[1];
    let far = all
        .iter()
        .map(at)
        .fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
    // The first corner is the lower end: the axes go away from it.
    if at(corner).abs() > far.abs() / 2.0 {
        ends.1
    } else {
        ends.0
    }
}

/// Whether bodies are one box: the same rectangle (the same size along two of the axes of the
/// first, in the same place) extruded from one plane each way, so that along the third they
/// touch or overlap. The first, with the box that holds all of them, and the others.
fn one_box(bodies: Vec<Body>) -> Option<(Body, Vec<Body>)> {
    if bodies.len() < 2 {
        return None;
    }
    let first = bodies[0].solid;
    // A rectangle is the same in each: width and height are the same, and only one axis, the
    // depth, differs.
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
    let mut joined = [(0.0, 0.0, 0.0); 3];
    let mut differs = Vec::new();
    for i in 0..3 {
        let axis = first.axes[i];
        let mut ranges = Vec::new();
        for b in &bodies {
            let (lo, hi, _) = b.solid.extent(axis)?;
            ranges.push((lo, hi));
        }
        if !matches!(bodies[0].by, Profile::Rectangle { .. }) {
            return None;
        }
        let same = ranges
            .iter()
            .all(|r| near(r.0, ranges[0].0) && near(r.1, ranges[0].1));
        let lo = ranges.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
        let hi = ranges.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max);
        if !same {
            differs.push(i);
            // They touch or overlap: no gap between them.
            let mut sorted = ranges.clone();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let reach = sorted.iter().skip(1).fold(sorted[0].1, |reach, r| {
                if r.0 <= reach + 1e-6 * (hi - lo).abs().max(1.0) {
                    reach.max(r.1)
                } else {
                    f64::NAN
                }
            });
            if reach.is_nan() {
                return None;
            }
        }
        joined[i] = (lo, hi, 0.0);
    }
    if differs.len() != 1
        || !bodies
            .iter()
            .all(|b| matches!(b.by, Profile::Rectangle { .. }))
    {
        return None;
    }
    // The box of all, in the axes of the first, measured from the origin of the world.
    let mut solid = first;
    solid.corner = [0.0; 3];
    for i in 0..3 {
        let s = parallel(first.axes[i], first.axes[i])?;
        let (lo, hi, _) = joined[i];
        (solid.from[i], solid.to[i]) = if s > 0.0 { (lo, hi) } else { (-hi, -lo) };
    }
    let mut it = bodies.into_iter();
    let mut head = it.next()?;
    head.solid = solid;
    Some((head, it.collect()))
}
