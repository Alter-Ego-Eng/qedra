//! Where things are and how large: placements, boxes and outlines, computed from
//! the records in the unit of the file.

use crate::building::{Building, Done, Record, refuse};
use crate::number::Decimal;

pub type Vector = [f64; 3];

/// Directions this close to parallel are parallel.
const PARALLEL: f64 = 1e-6;

pub fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` + `b` × `t`.
pub fn along(a: Vector, b: Vector, t: f64) -> Vector {
    [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t]
}

pub fn unit(a: Vector) -> Done<Vector> {
    let n = dot(a, a).sqrt();
    match n > 1e-12 && n.is_finite() {
        true => Ok([a[0] / n, a[1] / n, a[2] / n]),
        false => refuse("a direction of the file has no length"),
    }
}

/// Whether two unit vectors run along one line: 1 the same way, -1 the other.
pub fn parallel(a: Vector, b: Vector) -> Option<f64> {
    let d = dot(a, b);
    (d.abs() > 1.0 - PARALLEL).then_some(d.signum())
}

/// An origin and three axes at right angles.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub origin: Vector,
    pub axes: [Vector; 3],
}

pub const WORLD: Frame = Frame {
    origin: [0.0; 3],
    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
};

impl Frame {
    pub fn point(&self, p: Vector) -> Vector {
        along(self.origin, self.direction(p), 1.0)
    }

    pub fn direction(&self, d: Vector) -> Vector {
        (0..3).fold([0.0; 3], |sum, i| along(sum, self.axes[i], d[i]))
    }

    /// `d`, a direction of the world, as this frame has it.
    pub fn local(&self, d: Vector) -> Vector {
        [0, 1, 2].map(|i| dot(self.axes[i], d))
    }

    fn within(&self, inner: Frame) -> Frame {
        Frame {
            origin: self.point(inner.origin),
            axes: inner.axes.map(|a| self.direction(a)),
        }
    }
}

/// A box: a corner that all its edges are measured from, and along each of
/// three axes from where to where it goes.
#[derive(Debug, Clone, Copy)]
pub struct Solid {
    pub corner: Vector,
    pub axes: [Vector; 3],
    pub from: [f64; 3],
    pub to: [f64; 3],
}

impl Solid {
    /// From where to where it goes along `axis`, a unit vector along one of its
    /// own axes, measured from the origin of the world; and which of them.
    pub fn extent(&self, axis: Vector) -> Option<(f64, f64, usize)> {
        (0..3).find_map(|i| {
            let s = parallel(self.axes[i], axis)?;
            let base = dot(self.corner, axis);
            let (a, b) = (base + s * self.from[i], base + s * self.to[i]);
            Some((a.min(b), a.max(b), i))
        })
    }

    pub fn middle(&self) -> Vector {
        (0..3).fold(self.corner, |p, i| {
            along(p, self.axes[i], (self.from[i] + self.to[i]) / 2.0)
        })
    }
}

/// A closed outline in plan, in the world, and between which heights.
#[derive(Debug, Clone)]
pub struct Prism {
    pub corners: Vec<Vector>,
    pub from: f64,
    pub to: f64,
    /// Whether something is cut from it, so that it may be less.
    pub clipped: bool,
}

impl Prism {
    /// The stretches of a horizontal line inside the outline, as distances along
    /// `direction` from the origin of the world.
    pub fn stretches(&self, through: Vector, direction: Vector) -> Vec<(f64, f64)> {
        let across = [-direction[1], direction[0], 0.0];
        let side = |p: Vector| dot(p, across) - dot(through, across);
        let n = self.corners.len();
        let mut cuts: Vec<f64> = (0..n)
            .filter_map(|i| {
                let (p, q) = (self.corners[i], self.corners[(i + 1) % n]);
                let (a, b) = (side(p), side(q));
                // Half open: a corner on the line is counted once.
                ((a > 0.0) != (b > 0.0)).then(|| {
                    let t = a / (a - b);
                    dot(p, direction) * (1.0 - t) + dot(q, direction) * t
                })
            })
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.as_chunks().0.iter().map(|[a, b]| (*a, *b)).collect()
    }

    pub fn area(&self) -> f64 {
        area(&self.corners)
    }
}

/// The area of an outline in plan.
pub fn area(corners: &[Vector]) -> f64 {
    let n = corners.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (p, q) = (corners[i], corners[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    (twice / 2.0).abs()
}

/// A profile that is a rectangle: how its numbers say so.
#[derive(Debug, Clone)]
pub enum Profile {
    /// Two sizes about a middle; the record of the middle, if it is written.
    Rectangle { axes: Option<String> },
    /// Four corners, each a record of its own.
    Corners { curve: String, points: Vec<String> },
    /// Corners in one list; their places in it.
    List { curve: String, list: String },
}

/// An extrusion that is a box, with the records that say its size.
#[derive(Debug, Clone)]
pub struct Body {
    pub extrusion: String,
    pub profile: String,
    pub by: Profile,
    /// The profile's own axes, in its plane.
    pub flat: [[f64; 2]; 2],
    /// Where it is moved to, in the frame it is written in.
    pub direction: Vector,
    pub solid: Solid,
}

impl Building {
    fn numbers(&self, r: &Record, field: &str) -> Done<Vector> {
        let mut out = [0.0; 3];
        let all = r.list(field);
        if all.is_empty() || all.len() > 3 {
            return refuse(format!("{} has {} coordinates", r.number, all.len()));
        }
        for (o, text) in out.iter_mut().zip(&all) {
            *o = Decimal::read(text).map_or(f64::NAN, Decimal::value);
            if !o.is_finite() {
                return refuse(format!("{} holds the number {text}", r.number));
            }
        }
        Ok(out)
    }

    pub fn number_of(&self, r: &Record, field: &str) -> Done<f64> {
        let text = r.text(field);
        match text.and_then(Decimal::read) {
            Some(d) => Ok(d.value()),
            None => refuse(format!("{} says no {field}", r.number)),
        }
    }

    pub fn point(&self, number: &str) -> Done<Vector> {
        self.numbers(&self.expect(number, "Point")?, "coordinates")
    }

    pub fn direction(&self, number: &str) -> Done<Vector> {
        unit(self.numbers(&self.expect(number, "Direction")?, "ratios")?)
    }

    /// The record `number`, of the class it has to be.
    pub fn expect(&self, number: &str, class: &str) -> Done<Record> {
        let r = self.get(number)?;
        match r.class == class {
            true => Ok(r),
            false => refuse(format!(
                "{number} is an {}, which is not measured here",
                self.kind(number)
            )),
        }
    }

    /// An origin with its axes, in space or in a plane.
    pub fn axes(&self, number: Option<&str>) -> Done<Frame> {
        let Some(number) = number else {
            return Ok(WORLD);
        };
        let r = self.get(number)?;
        let origin = self.point(r.said("location"))?;
        let of =
            |field: &str, other: Vector| r.text(field).map_or(Ok(other), |n| self.direction(n));
        let z = match r.class.as_str() {
            "Axes" => of("axis", [0.0, 0.0, 1.0])?,
            "FlatAxes" => [0.0, 0.0, 1.0],
            _ => {
                return refuse(format!(
                    "{number} is an {}, which is not measured here",
                    self.kind(number)
                ));
            }
        };
        let first = match parallel(z, [1.0, 0.0, 0.0]) {
            None => [1.0, 0.0, 0.0],
            Some(_) => [0.0, 1.0, 0.0],
        };
        let x = of("direction", first)?;
        // The part of x at a right angle to z.
        let x = unit(along(x, z, -dot(x, z)))?;
        Ok(Frame {
            origin,
            axes: [x, cross(z, x), z],
        })
    }

    /// Where a thing stands in the world.
    pub fn placement(&self, number: Option<&str>) -> Done<Frame> {
        let mut chain = Vec::new();
        let mut next = number.map(String::from);
        while let Some(n) = next {
            if chain.len() > 100 {
                return refuse(format!("the placement {n} stands within itself"));
            }
            let r = self.expect(&n, "Placement")?;
            chain.push(self.axes(r.text("axes"))?);
            next = r.text("parent").map(String::from);
        }
        Ok(chain.iter().rev().fold(WORLD, |f, inner| f.within(*inner)))
    }

    /// The axes the profile of an extrusion is drawn in, for a thing that stands
    /// in `frame`.
    pub fn stands(&self, extrusion: &Record, frame: Frame) -> Done<Frame> {
        Ok(frame.within(self.axes(extrusion.text("axes"))?))
    }

    /// The extrusion `number` as a box, for a thing that stands in `frame`.
    pub fn body(&self, number: &str, frame: Frame) -> Done<Body> {
        let e = self.expect(number, "Extrusion")?;
        let stands = frame.within(self.axes(e.text("axes"))?);
        let local = self.direction(e.said("direction"))?;
        if parallel(local, [0.0, 0.0, 1.0]).is_none() {
            return refuse(format!(
                "{number} is moved aslant, not straight from its profile"
            ));
        }
        let depth = self.number_of(&e, "depth")?;
        let p = self.get(e.said("profile"))?;
        let (by, origin, flat, sizes) = self.rectangle(&p)?;
        let [[ax, ay], [bx, by_]] = flat;
        let place = stands.point([origin[0], origin[1], 0.0]);
        let inner = self.axes(e.text("axes"))?;
        Ok(Body {
            extrusion: number.to_string(),
            profile: p.number.clone(),
            by,
            flat,
            direction: inner.direction(local),
            solid: Solid {
                corner: place,
                axes: [
                    stands.direction([ax, ay, 0.0]),
                    stands.direction([bx, by_, 0.0]),
                    stands.direction(local),
                ],
                from: [sizes[0].0, sizes[1].0, 0.0],
                to: [sizes[0].1, sizes[1].1, depth],
            },
        })
    }

    /// A profile that is a rectangle: its middle or first corner, its axes and
    /// from where to where it goes along each.
    #[allow(clippy::type_complexity)]
    fn rectangle(&self, p: &Record) -> Done<(Profile, [f64; 2], [[f64; 2]; 2], [(f64, f64); 2])> {
        if p.class == "Rectangle" {
            let f = self.axes(p.text("axes"))?;
            let half = [
                self.number_of(p, "xSize")? / 2.0,
                self.number_of(p, "ySize")? / 2.0,
            ];
            return Ok((
                Profile::Rectangle {
                    axes: p.text("axes").map(String::from),
                },
                [f.origin[0], f.origin[1]],
                [[f.axes[0][0], f.axes[0][1]], [f.axes[1][0], f.axes[1][1]]],
                [(-half[0], half[0]), (-half[1], half[1])],
            ));
        }
        let (by, mut corners) = self.outline(p)?;
        if corners.len() == 5 && near(corners[0], corners[4], 1e-9) {
            corners.pop();
        }
        let no = || format!("the profile {} is no rectangle", p.number);
        let [a, b, c, d] = corners[..] else {
            return refuse(no());
        };
        let side = |p: Vector, q: Vector| along(q, p, -1.0);
        let (ab, ad, bc) = (side(a, b), side(a, d), side(b, c));
        let x = unit(ab)?;
        let y = unit(ad)?;
        if dot(x, y).abs() > PARALLEL || !near(ad, bc, 1e-6) {
            return refuse(no());
        }
        let (w, h) = (dot(ab, x), dot(ad, y));
        Ok((
            by,
            [a[0], a[1]],
            [[x[0], x[1]], [y[0], y[1]]],
            [(0.0, w), (0.0, h)],
        ))
    }

    /// The corners of a profile of straight lines, in its plane.
    pub fn outline(&self, p: &Record) -> Done<(Profile, Vec<Vector>)> {
        if p.class != "Outline" {
            return refuse(format!(
                "the profile {} is an {}, which is not measured here",
                p.number,
                self.kind(&p.number)
            ));
        }
        let curve = self.get(p.said("curve"))?;
        match curve.class.as_str() {
            "Polyline" => {
                let points = curve.list("points");
                let all: Done<Vec<Vector>> = points.iter().map(|n| self.point(n)).collect();
                Ok((
                    Profile::Corners {
                        curve: curve.number,
                        points,
                    },
                    all?,
                ))
            }
            "IndexedCurve" => {
                let list = self.expect(curve.said("points"), "PointList")?;
                let plain = straight(curve.said("segments"));
                let pairs = pairs(&list);
                let (Some(true), Some(all)) = (plain, pairs) else {
                    return refuse(format!(
                        "the outline {} has arcs, or takes its points in an order of its own",
                        curve.number
                    ));
                };
                Ok((
                    Profile::List {
                        curve: curve.number,
                        list: list.number,
                    },
                    all,
                ))
            }
            _ => refuse(format!(
                "the outline {} is an {}, which is not measured here",
                curve.number,
                self.kind(&curve.number)
            )),
        }
    }

    /// The representations of a thing, those of its body first.
    pub fn representations(&self, thing: &Record) -> Done<Vec<Record>> {
        let Some(shape) = thing.text("shape") else {
            return Ok(Vec::new());
        };
        let shape = self.expect(shape, "Shape")?;
        let all: Done<Vec<Record>> = shape
            .list("representations")
            .iter()
            .map(|n| self.get(n))
            .collect();
        let mut all = all?;
        all.sort_by_key(|r| !is_body(r));
        Ok(all)
    }

    /// The corners of an extrusion, clipped or not, at both its ends.
    fn ends_of(&self, item: &str, frame: Frame) -> Option<Vec<Vector>> {
        let mut r = self.find(item)?;
        for _ in 0..100 {
            if r.class != "Clipped" {
                break;
            }
            // More than the first part, where it is joined to another.
            if r.said("operator").contains("UNION") {
                return None;
            }
            r = self.find(r.text("first")?)?;
        }
        if r.class != "Extrusion" {
            return None;
        }
        let stands = self.stands(&r, frame).ok()?;
        let way = stands.direction(self.direction(r.text("direction")?).ok()?);
        let depth = self.number_of(&r, "depth").ok()?;
        let mut profile = self.find(r.text("profile")?)?;
        if self.kind(&profile.number) == "IFCARBITRARYPROFILEDEFWITHVOIDS" {
            // Its outer curve, which it names first, goes around all of it.
            let place = self.document.find(&profile.number)?;
            let outer = self.document.refers_to(place).next()?;
            profile.class = "Outline".to_string();
            profile.fields.insert("curve".to_string(), outer.into());
        }
        let flat = self.corners(&profile).ok()?;
        let near: Vec<Vector> = flat.into_iter().map(|c| stands.point(c)).collect();
        let far: Vec<Vector> = near.iter().map(|c| along(*c, way, depth)).collect();
        Some([near, far].concat())
    }

    /// Points that a thing drawn by its faces, or by extrusions, lies between: how far
    /// it reaches at most, where its sizes are not measured.
    pub fn points_of(&self, thing: &Record) -> Option<Vec<Vector>> {
        const FACES: [&str; 5] = [
            "IFCFACETEDBREP",
            "IFCFACEBASEDSURFACEMODEL",
            "IFCSHELLBASEDSURFACEMODEL",
            "IFCTRIANGULATEDFACESET",
            "IFCPOLYGONALFACESET",
        ];
        let frame = self.placement(thing.text("placement")).ok()?;
        let (mut todo, mut out) = (Vec::new(), Vec::new());
        for r in self
            .representations(thing)
            .ok()?
            .iter()
            .filter(|r| is_body(r))
        {
            for item in r.list("items") {
                if let Some(ends) = self.ends_of(&item, frame) {
                    out.extend(ends);
                    continue;
                }
                if !FACES.contains(&self.kind(&item).as_str()) {
                    return None;
                }
                todo.push(item);
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            let place = self.document.find(&n)?;
            match self.document.class(place) {
                "Point" => out.push(frame.point(self.point(&n).ok()?)),
                _ if self.kind(&n) == "IFCCARTESIANPOINTLIST3D" => {
                    let text = &self.document.text()[self.document.span(place)];
                    let numbers = text.split_once("((")?.1.split_once("))")?.0;
                    for triple in numbers.split(')') {
                        let all: Option<Vec<f64>> = triple
                            .trim_start_matches([',', '(', ' ', '\r', '\n'])
                            .split(',')
                            .map(|x| Decimal::read(x.trim()).map(Decimal::value))
                            .collect();
                        let [x, y, z] = all?[..] else { return None };
                        out.push(frame.point([x, y, z]));
                    }
                }
                _ => todo.extend(self.document.refers_to(place).map(String::from)),
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// The body of a wall or a space as upright prisms.
    pub fn prisms(&self, thing: &Record) -> Done<Vec<Prism>> {
        let frame = self.placement(thing.text("placement"))?;
        let mut out = Vec::new();
        for r in self.representations(thing)?.iter().filter(|r| is_body(r)) {
            for item in r.list("items") {
                out.push(self.prism(&item, frame)?);
            }
        }
        match out.is_empty() {
            true => refuse(format!("{} has no body of its own", thing.called())),
            false => Ok(out),
        }
    }

    /// The corners of a profile of straight lines, a rectangle's too.
    fn corners(&self, p: &Record) -> Done<Vec<Vector>> {
        match p.class.as_str() {
            "Rectangle" => {
                let (_, o, [x, y], [(a, b), (c, d)]) = self.rectangle(p)?;
                let at =
                    |s: f64, t: f64| [o[0] + x[0] * s + y[0] * t, o[1] + x[1] * s + y[1] * t, 0.0];
                Ok(vec![at(a, c), at(b, c), at(b, d), at(a, d)])
            }
            _ => Ok(self.outline(p)?.1),
        }
    }

    fn prism(&self, number: &str, frame: Frame) -> Done<Prism> {
        let mut r = self.get(number)?;
        let mut clipped = false;
        let mut left = 100;
        while r.class == "Clipped" && left > 0 {
            if !r.said("operator").contains("DIFFERENCE") {
                return refuse(format!("the body {number} is joined of several"));
            }
            clipped = true;
            left -= 1;
            r = self.get(r.said("first"))?;
        }
        if r.class != "Extrusion" {
            return refuse(format!(
                "the body {} is an {}, whose faces are not taken for sizes",
                r.number,
                self.kind(&r.number)
            ));
        }
        let stands = frame.within(self.axes(r.text("axes"))?);
        let way = stands.direction(self.direction(r.said("direction"))?);
        let depth = self.number_of(&r, "depth")?;
        let p = self.get(r.said("profile"))?;
        let flat = self.corners(&p)?;
        let corners: Vec<Vector> = flat.into_iter().map(|c| stands.point(c)).collect();
        if let Some(s) = parallel(way, [0.0, 0.0, 1.0]) {
            let z = corners[0][2];
            if corners
                .iter()
                .any(|c| (c[2] - z).abs() > depth.abs() * 1e-6)
            {
                return refuse(format!("the body {} does not stand upright", r.number));
            }
            let (a, b) = (z, z + s * depth);
            return Ok(Prism {
                corners,
                from: a.min(b),
                to: a.max(b),
                clipped,
            });
        }
        // A wall drawn standing up and moved sideways: a box, or nothing.
        let body = self.body(&r.number, frame)?;
        let up = [0.0, 0.0, 1.0];
        let Some((from, to, k)) = body.solid.extent(up) else {
            return refuse(format!("the body {} does not stand upright", r.number));
        };
        let s = body.solid;
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        let at = |a: f64, b: f64| along(along(s.corner, s.axes[i], a), s.axes[j], b);
        Ok(Prism {
            corners: vec![
                at(s.from[i], s.from[j]),
                at(s.to[i], s.from[j]),
                at(s.to[i], s.to[j]),
                at(s.from[i], s.to[j]),
            ],
            from,
            to,
            clipped,
        })
    }
}

/// Whether a representation is the thing itself, rather than its axis, its
/// outline in plan or its box.
pub fn is_body(r: &Record) -> bool {
    matches!(r.text("identifier"), Some("Body" | "Facetation") | None)
}

fn near(a: Vector, b: Vector, share: f64) -> bool {
    let size = dot(a, a).max(dot(b, b)).sqrt();
    let d = along(a, b, -1.0);
    dot(d, d).sqrt() <= size * share + 1e-9
}

/// The points of a list, as they are written.
pub fn pairs(list: &Record) -> Option<Vec<Vector>> {
    let all = list.fields.get("points")?.as_array()?;
    all.iter()
        .map(|p| {
            let c = p["coordinates"].as_array()?;
            let n = |i: usize| Some(Decimal::read(c.get(i)?.as_str()?)?.value());
            Some([n(0)?, n(1)?, 0.0])
        })
        .collect()
}

/// Whether the segments of an indexed curve are lines from each point to the
/// next; none when it cannot be told.
fn straight(segments: &str) -> Option<bool> {
    if segments.is_empty() {
        return Some(true);
    }
    if segments.contains("ARC") {
        return Some(false);
    }
    let numbers: Option<Vec<usize>> = segments
        .split(|c: char| !c.is_ascii_digit())
        .filter(|w| !w.is_empty())
        .map(|w| w.parse().ok())
        .collect();
    let mut seen: Vec<usize> = Vec::new();
    for n in numbers? {
        if seen.last() != Some(&n) {
            seen.push(n);
        }
    }
    let closed = seen.last() == Some(&1);
    let steps = seen.windows(2).filter(|w| w[1] != w[0] + 1).count();
    Some(steps == usize::from(closed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_through_an_outline() {
        // An L, 4 by 3, its arm 1 wide.
        let l = Prism {
            corners: [[0, 0], [4, 0], [4, 1], [1, 1], [1, 3], [0, 3]]
                .iter()
                .map(|p| [f64::from(p[0]), f64::from(p[1]), 0.0])
                .collect(),
            from: 0.0,
            to: 3.0,
            clipped: false,
        };
        let x = [1.0, 0.0, 0.0];
        assert_eq!(l.stretches([0.0, 0.5, 0.0], x), [(0.0, 4.0)]);
        assert_eq!(l.stretches([0.0, 2.0, 0.0], x), [(0.0, 1.0)]);
        assert!(l.stretches([0.0, 5.0, 0.0], x).is_empty());
        assert_eq!(l.stretches([0.5, 0.0, 0.0], [0.0, 1.0, 0.0]), [(0.0, 3.0)]);
        assert_eq!(l.area(), 6.0);
    }

    #[test]
    fn the_segments_of_a_curve() {
        for (text, lines) in [
            ("", Some(true)),
            ("(IFCLINEINDEX((1,2,3,4,1)))", Some(true)),
            (
                "(IFCLINEINDEX((1,2)),IFCLINEINDEX((2,3)),IFCLINEINDEX((3,4)),IFCLINEINDEX((4,1)))",
                Some(true),
            ),
            ("(IFCLINEINDEX((1,3,2,4,1)))", Some(false)),
            ("(IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,1)))", Some(false)),
        ] {
            assert_eq!(straight(text), lines, "{text}");
        }
    }
}
