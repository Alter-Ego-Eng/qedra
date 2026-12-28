//! How far a thing reaches: its body as outlines in plan between two heights where
//! it is drawn by plain extrusions, else the points it lies between. Wider than the thing
//! where that cannot be told, never narrower; or why nothing is known.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use qed_model::grammar::step_text;

use crate::building::{Building, Done, Record};
use crate::geometry::{Frame, Prism, Vector, along, cross, dot, pairs, parallel, unit};
use crate::number::Decimal;

const UP: Vector = [0.0, 0.0, 1.0];

/// How well an outline says where the thing is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Exact {
    /// It is the thing.
    Yes,
    /// It is as far as a cut along this direction sees; its height may vary across it.
    Along(Vector),
    /// Something is cut from it, or it has curves: the thing is within it.
    Cut,
    /// The thing is within the box about these points.
    Points,
}

/// A part of a body, seen in plan.
#[derive(Debug, Clone)]
pub struct Drawn {
    /// Its outline and those of the holes through it.
    pub loops: Vec<Vec<Vector>>,
    pub height: (f64, f64),
    pub exact: Exact,
}

/// Points of drawings that several things share, found once.
#[derive(Debug, Default)]
pub struct Shared(RefCell<BTreeMap<String, Option<Rc<Vec<Vector>>>>>);

/// The attributes of a record, or the items of a list, as they are written in `(…)`.
pub fn arguments(content: &str) -> Vec<&str> {
    let inner = content.trim();
    let inner = inner.strip_prefix('(').unwrap_or(inner);
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    let bytes = inner.as_bytes();
    let (mut out, mut from, mut depth, mut i) = (Vec::new(), 0, 0i32, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => i += step_text::length(&inner[i..]).unwrap_or(1) - 1,
            b'/' if bytes[i..].starts_with(b"/*") => {
                i += inner[i..].find("*/").map_or(1, |n| n + 1);
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                out.push(inner[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !(out.is_empty() && inner.trim().is_empty()) {
        out.push(inner[from..].trim());
    }
    out
}

fn number(text: &str) -> Option<f64> {
    let x = Decimal::read(text)?.value();
    x.is_finite().then_some(x)
}

/// The corners of a box about `c`, as large each way as `r` says.
fn about(c: Vector, r: f64, out: &mut Vec<Vector>) {
    for i in 0..8 {
        let side = |bit: i32| if i & bit == 0 { -r } else { r };
        out.push([c[0] + side(1), c[1] + side(2), c[2] + side(4)]);
    }
}

fn points(points: Vec<Vector>) -> Option<Drawn> {
    let z = |f: fn(f64, f64) -> f64, from: f64| points.iter().map(|p| p[2]).fold(from, f);
    let height = (z(f64::min, f64::INFINITY), z(f64::max, f64::NEG_INFINITY));
    (!points.is_empty()).then_some(Drawn {
        loops: vec![points],
        height,
        exact: Exact::Points,
    })
}

/// The kinds of records that say no more of the thing itself than its drawing, its
/// size or its place in plan.
fn is_solid(r: &Record) -> bool {
    !matches!(
        r.text("identifier"),
        Some(
            "Axis"
                | "FootPrint"
                | "Plan"
                | "Annotation"
                | "Profile"
                | "Box"
                | "Clearance"
                | "CoG"
                | "Lighting"
                | "Reference"
                | "Row"
        )
    )
}

/// What a person calls a kind of thing: `IFCFURNISHINGELEMENT`, furnishing element.
fn word(kind: &str) -> String {
    let mut word = kind.trim_start_matches("IFC").to_lowercase();
    word = word.trim_end_matches("standardcase").to_string();
    for last in [
        "element",
        "flight",
        "proxy",
        "part",
        "appliance",
        "terminal",
        "equipment",
        "fixture",
        "segment",
        "fitting",
        "assembly",
        "heater",
    ] {
        if let Some(first) = word.strip_suffix(last).filter(|f| !f.is_empty()) {
            word = format!("{first} {last}");
            break;
        }
    }
    word
}

impl Building {
    /// A record that has a place and a shape, whatever its kind: every such kind
    /// begins with the same seven attributes.
    pub fn product(&self, place: usize) -> Option<Record> {
        let mut r = self.at(place);
        if r.text("placement").is_some() {
            r.fields
                .insert("what".into(), word(&self.kind(&r.number)).into());
            return Some(r);
        }
        if r.class != "Other" {
            return None;
        }
        let content = r.said("content").to_string();
        let all = arguments(&content);
        let [id, _, name, _, _, placement, shape, ..] = all[..] else {
            return None;
        };
        let text = |t: &str| {
            let inner = t.strip_prefix('\'')?.strip_suffix('\'')?;
            Some(step_text::said(inner))
        };
        if !(placement.starts_with('#') && (shape.starts_with('#') || shape == "$")) {
            return None;
        }
        r.fields.insert("globalId".into(), text(id)?.into());
        r.fields.insert("placement".into(), placement.into());
        if let Some(name) = text(name) {
            r.fields.insert("name".into(), name.into());
        }
        if shape != "$" {
            r.fields.insert("shape".into(), shape.into());
        }
        r.fields
            .insert("what".into(), word(&self.kind(&r.number)).into());
        Some(r)
    }

    /// The same by its number.
    pub fn thing(&self, number: &str) -> Done<Record> {
        let place = self.document.find(number);
        match place.and_then(|p| self.product(p)) {
            Some(r) => Ok(r),
            None => self.get(number),
        }
    }

    /// Everything of the file that is drawn, in its order: what its shape says is there.
    pub fn drawn_things(&self) -> Vec<Record> {
        let mut all: BTreeSet<usize> = BTreeSet::new();
        for shape in self.of_class("Shape") {
            all.extend(self.document.referrers(shape).iter().map(|r| r.record));
        }
        all.into_iter().filter_map(|r| self.product(r)).collect()
    }

    /// The parts a thing is drawn as; none for one that has no body. Else the kind of record that
    /// is not measured.
    pub fn drawn(&self, thing: &Record, shared: &Shared) -> Result<Vec<Drawn>, String> {
        let frame = self
            .placement(thing.text("placement"))
            .map_err(|e| e.to_string())?;
        let all = self.representations(thing).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for item in all
            .iter()
            .filter(|r| is_solid(r))
            .flat_map(|r| r.list("items"))
        {
            match self.item(&item, frame, shared, 0) {
                Some(parts) => out.extend(parts),
                // The box the file gives, if it gives one.
                None => {
                    let of_box = |r: &&Record| r.text("identifier") == Some("Box");
                    let boxed = all
                        .iter()
                        .find(of_box)
                        .and_then(|r| self.item(r.list("items").first()?, frame, shared, 0));
                    return boxed.ok_or_else(|| format!("it is drawn by an {}", self.kind(&item)));
                }
            }
        }
        Ok(out)
    }

    fn item(&self, n: &str, frame: Frame, shared: &Shared, deep: u32) -> Option<Vec<Drawn>> {
        if deep > 30 {
            return None;
        }
        let r = self.find(n)?;
        match r.class.as_str() {
            "Extrusion" => Some(vec![self.swept(&r, frame)?]),
            "Clipped" => {
                let mut first = self.item(r.text("first")?, frame, shared, deep + 1)?;
                if r.said("operator").contains("UNION") {
                    first.extend(self.item(r.text("second")?, frame, shared, deep + 1)?);
                } else {
                    for d in &mut first {
                        if d.exact != Exact::Points {
                            d.exact = Exact::Cut;
                        }
                    }
                }
                Some(first)
            }
            "Mapped" => {
                let map = self.find(r.text("map")?)?;
                let to = self.transform(&self.find(r.text("target")?)?)?;
                let at = self.axes(map.text("axes")).ok()?;
                let mut frames = vec![frame.within(to)];
                // Programs differ in which way the origin of the map is taken.
                let shift = dot(at.origin, at.origin) > 0.0
                    || (0..3)
                        .any(|i| parallel(at.axes[i], crate::geometry::WORLD.axes[i]) != Some(1.0));
                if shift {
                    frames.push(frame.within(to).within(at));
                    frames.push(frame.within(to).within(at.inverse()));
                }
                let items = self.find(map.text("representation")?)?.list("items");
                let mut out = Vec::new();
                for f in frames {
                    for i in &items {
                        out.extend(self.item(i, f, shared, deep + 1)?);
                    }
                }
                Some(out)
            }
            _ if self.kind(n) == "IFCCSGSOLID" => {
                let tree = arguments(r.said("content")).first()?.to_string();
                self.item(&tree, frame, shared, deep + 1)
            }
            _ => {
                let known = shared.0.borrow().get(n).cloned();
                let local = known.unwrap_or_else(|| {
                    let found = self.cloud(&r).map(Rc::new);
                    shared.0.borrow_mut().insert(n.to_string(), found.clone());
                    found
                })?;
                points(local.iter().map(|p| frame.point(*p)).collect()).map(|d| vec![d])
            }
        }
    }

    /// Where a shared drawing goes, as a frame whose axes are as long as it is stretched.
    fn transform(&self, t: &Record) -> Option<Frame> {
        if t.class != "Transform" {
            return None;
        }
        let of = |name: &str| t.text(name).map(|n| self.direction(n)).transpose();
        let (x, y, z) = (of("xAxis").ok()?, of("yAxis").ok()?, of("zAxis").ok()?);
        let z = z.unwrap_or(UP);
        let x = x.unwrap_or(match (y, parallel(z, [1.0, 0.0, 0.0])) {
            (Some(y), _) => cross(y, z),
            (None, None) => [1.0, 0.0, 0.0],
            (None, Some(_)) => [0.0, 1.0, 0.0],
        });
        let x = unit(along(x, z, -dot(x, z))).ok()?;
        let right = cross(z, x);
        // It may be the mirrored one.
        let y = match y {
            Some(y) if dot(y, right) < 0.0 => right.map(|c| -c),
            _ => right,
        };
        let one = |name: &str, other: f64| t.text(name).and_then(number).unwrap_or(other);
        let scale = one("scale", 1.0);
        let long = [scale, one("yScale", scale), one("zScale", scale)];
        let axes = [x, y, z];
        Some(Frame {
            origin: self.point(t.said("origin")).ok()?,
            axes: [0, 1, 2].map(|i| axes[i].map(|c| c * long[i])),
        })
    }

    /// The outlines of a profile in its plane, its own first; and whether they are its lines, or
    /// lie about its curves.
    fn loops(&self, p: &Record) -> Option<(Vec<Vec<Vector>>, bool)> {
        if let Ok(corners) = self.corners(p) {
            return Some((vec![corners], true));
        }
        let kind = self.kind(&p.number);
        let content = p.said("content").to_string();
        let all = arguments(&content);
        let curves: Vec<String> = match kind.as_str() {
            "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
                let mut c = vec![all.get(2)?.to_string()];
                c.extend(arguments(all.get(3)?).into_iter().map(String::from));
                c
            }
            _ if p.class == "Outline" => vec![p.text("curve")?.to_string()],
            _ => return self.named_profile(&kind, &all),
        };
        let (mut out, mut plain) = (Vec::new(), true);
        for (i, c) in curves.iter().enumerate() {
            let mut one = p.clone();
            one.class = "Outline".into();
            one.fields.insert("curve".into(), c.clone().into());
            match self.outline(&one) {
                Ok((_, corners)) => out.push(corners),
                Err(_) => {
                    plain = false;
                    // A curved hole takes nothing from how far it reaches.
                    if i == 0 {
                        out.push(flat_box(&self.gather(c)?)?);
                    }
                }
            }
        }
        Some((out, plain))
    }

    /// A rectangle about a profile that is named with its sizes: a circle, a beam's section.
    fn named_profile(&self, kind: &str, all: &[&str]) -> Option<(Vec<Vec<Vector>>, bool)> {
        let place = all.get(2)?;
        let at = self.axes(place.starts_with('#').then_some(*place)).ok()?;
        let sizes: Vec<f64> = all[3..].iter().filter_map(|x| number(x)).collect();
        let most = sizes.iter().fold(0.0f64, |a, b| a.max(b.abs()));
        let half = match kind {
            "IFCCIRCLEPROFILEDEF"
            | "IFCCIRCLEHOLLOWPROFILEDEF"
            | "IFCELLIPSEPROFILEDEF"
            | "IFCZSHAPEPROFILEDEF" => most,
            "IFCRECTANGLEHOLLOWPROFILEDEF"
            | "IFCROUNDEDRECTANGLEPROFILEDEF"
            | "IFCISHAPEPROFILEDEF"
            | "IFCASYMMETRICISHAPEPROFILEDEF"
            | "IFCLSHAPEPROFILEDEF"
            | "IFCTSHAPEPROFILEDEF"
            | "IFCUSHAPEPROFILEDEF"
            | "IFCCSHAPEPROFILEDEF" => most / 2.0,
            "IFCTRAPEZIUMPROFILEDEF" => sizes.iter().map(|x| x.abs()).sum(),
            _ => return None,
        };
        if half <= 0.0 {
            return None;
        }
        let corner = |x: f64, y: f64| at.point([x * half, y * half, 0.0]);
        let all = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        Some((vec![all.map(|(x, y)| corner(x, y)).to_vec()], false))
    }

    fn swept(&self, r: &Record, frame: Frame) -> Option<Drawn> {
        let stands = frame.within(self.axes(r.text("axes")).ok()?);
        let way = stands.direction(self.direction(r.text("direction")?).ok()?);
        let depth = self.number_of(r, "depth").ok()?;
        let profile = self.find(r.text("profile")?)?;
        let (loops, plain) = self.loops(&profile)?;
        let near: Vec<Vec<Vector>> = (loops.iter())
            .map(|l| l.iter().map(|c| stands.point(*c)).collect())
            .collect();
        let goes = unit(way).ok()?;
        let far = way.map(|c| c * depth);
        let outer = near.first()?;
        let z = outer.first()?[2];
        let size = dot(far, far).sqrt();
        let level = outer.iter().all(|c| (c[2] - z).abs() <= size * 1e-6);
        if parallel(goes, UP).is_some() && level {
            let to = z + far[2];
            return Some(Drawn {
                loops: near,
                height: (z.min(to), z.max(to)),
                exact: if plain { Exact::Yes } else { Exact::Cut },
            });
        }
        let ends: Vec<Vector> = (outer.iter())
            .flat_map(|c| [*c, along(*c, far, 1.0)])
            .collect();
        if goes[2].abs() > 1e-6 {
            return points(ends);
        }
        // Lying down: a rectangle in plan, whatever its section.
        let side = cross(UP, goes);
        let span = |axis: Vector| {
            let of = ends.iter().map(|p| dot(*p, axis));
            of.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| {
                (s.0.min(v), s.1.max(v))
            })
        };
        let (l, w, height) = (span(goes), span(side), span(UP));
        let at = |a: f64, b: f64| along(goes.map(|c| c * a), side, b);
        let n = outer.len();
        let upright = plain
            && near.len() == 1
            && n <= 5
            && (0..n).all(|i| {
                let d = along(outer[(i + 1) % n], outer[i], -1.0);
                dot(d, UP).abs().min(dot(d, side).abs()) <= size * 1e-6
            });
        Some(Drawn {
            loops: vec![vec![at(l.0, w.0), at(l.1, w.0), at(l.1, w.1), at(l.0, w.1)]],
            height,
            exact: if upright {
                Exact::Yes
            } else {
                Exact::Along(goes)
            },
        })
    }

    /// Points that a drawing lies between, in its own axes.
    fn cloud(&self, r: &Record) -> Option<Vec<Vector>> {
        let kind = self.kind(&r.number);
        let content = r.said("content").to_string();
        let all = arguments(&content);
        let n = |i: usize| all.get(i).and_then(|x| number(x));
        let mut out = Vec::new();
        match kind.as_str() {
            "IFCBOUNDINGBOX" => {
                let c = self.point(all.first()?).ok()?;
                let size = [n(1)?, n(2)?, n(3)?];
                for i in 0..8 {
                    let on = |k: usize| if i >> k & 1 == 1 { size[k] } else { 0.0 };
                    out.push([c[0] + on(0), c[1] + on(1), c[2] + on(2)]);
                }
            }
            "IFCSWEPTDISKSOLID" | "IFCSWEPTDISKSOLIDPOLYGONAL" => {
                let r = n(1)?;
                for p in self.gather(all.first()?)? {
                    about(p, r, &mut out);
                }
            }
            "IFCBLOCK"
            | "IFCRECTANGULARPYRAMID"
            | "IFCRIGHTCIRCULARCYLINDER"
            | "IFCRIGHTCIRCULARCONE"
            | "IFCSPHERE" => {
                let at = self.axes(all.first().copied()).ok()?;
                let (low, high) = match kind.as_str() {
                    "IFCBLOCK" => ([0.0; 3], [n(1)?, n(2)?, n(3)?]),
                    "IFCRECTANGULARPYRAMID" => ([0.0; 3], [n(1)?, n(2)?, n(3)?]),
                    "IFCSPHERE" => ([-n(1)?; 3], [n(1)?; 3]),
                    _ => ([-n(2)?, -n(2)?, 0.0], [n(2)?, n(2)?, n(1)?]),
                };
                for i in 0..8 {
                    let on = |k: usize| if i >> k & 1 == 1 { high[k] } else { low[k] };
                    out.push(at.point([on(0), on(1), on(2)]));
                }
            }
            "IFCREVOLVEDAREASOLID" => {
                let at = self
                    .axes(Some(all.get(1)?).filter(|x| x.starts_with('#')).copied())
                    .ok()?;
                let axis = self.find(all.get(2)?)?;
                let said = axis.said("content").to_string();
                let of = arguments(&said);
                let on = self.point(of.first()?).ok()?;
                let way = match of.get(1).filter(|x| x.starts_with('#')) {
                    Some(d) => self.direction(d).ok()?,
                    None => UP,
                };
                let (loops, _) = self.loops(&self.find(all.first()?)?)?;
                for p in loops.first()? {
                    // Anywhere on its circle about the axis.
                    let from = along(*p, on, -1.0);
                    let foot = along(on, way, dot(from, way));
                    let far = along(*p, foot, -1.0);
                    let mut ring = Vec::new();
                    about(foot, dot(far, far).sqrt(), &mut ring);
                    out.extend(ring.into_iter().map(|c| at.point(c)));
                }
            }
            _ => {
                const STARTS: [&str; 16] = [
                    "IFCFACETEDBREP",
                    "IFCFACETEDBREPWITHVOIDS",
                    "IFCADVANCEDBREP",
                    "IFCADVANCEDBREPWITHVOIDS",
                    "IFCFACEBASEDSURFACEMODEL",
                    "IFCSHELLBASEDSURFACEMODEL",
                    "IFCTRIANGULATEDFACESET",
                    "IFCTRIANGULATEDIRREGULARNETWORK",
                    "IFCPOLYGONALFACESET",
                    "IFCGEOMETRICSET",
                    "IFCGEOMETRICCURVESET",
                    "IFCPOLYLINE",
                    "IFCINDEXEDPOLYCURVE",
                    "IFCCOMPOSITECURVE",
                    "IFCTRIMMEDCURVE",
                    "IFCCIRCLE",
                ];
                if !STARTS.contains(&kind.as_str()) {
                    return None;
                }
                out = self.gather(&r.number)?;
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// Points that the faces and curves reached from a record lie between; none where
    /// something is reached whose points would not say so.
    fn gather(&self, from: &str) -> Option<Vec<Vector>> {
        let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
        let mut todo = vec![from.to_string()];
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            let place = self.document.find(&n)?;
            match self.document.class(place) {
                "Point" => {
                    out.push(self.point(&n).ok()?);
                    continue;
                }
                "Direction" => continue,
                "PointList" => {
                    out.extend(pairs(&self.at(place))?);
                    continue;
                }
                "IndexedCurve" => {
                    self.arcs(&self.at(place), &mut out)?;
                }
                "Extrusion" | "Clipped" | "Mapped" => return None,
                _ => {}
            }
            let kind = self.kind(&n);
            let record = self.at(place);
            let all = arguments(record.said("content"));
            let size = |i: usize| all.get(i).and_then(|x| number(x));
            let centre = || Some(self.axes(Some(all.first()?)).ok()?.origin);
            match kind.as_str() {
                "IFCCARTESIANPOINTLIST3D" => {
                    for one in arguments(all.first()?) {
                        let xyz: Option<Vec<f64>> =
                            arguments(one).into_iter().map(number).collect();
                        let [x, y, z] = xyz?[..] else { return None };
                        out.push([x, y, z]);
                    }
                }
                "IFCCIRCLE" | "IFCSPHERICALSURFACE" => about(centre()?, size(1)?, &mut out),
                "IFCELLIPSE" => about(centre()?, size(1)?.max(size(2)?), &mut out),
                "IFCTOROIDALSURFACE" => about(centre()?, size(1)? + size(2)?, &mut out),
                "IFCTRIMMEDCURVE" => {
                    let basis = all.first()?;
                    if self.kind(basis) == "IFCLINE" {
                        // From point to point: else its ends are not written.
                        for trim in [all.get(1)?, all.get(2)?] {
                            let mut ends = arguments(trim).into_iter();
                            todo.push(ends.find(|x| x.starts_with('#'))?.to_string());
                        }
                    } else {
                        todo.push(basis.to_string());
                    }
                }
                // What a face lies on goes on past it: its edges say where it ends.
                "IFCLINE"
                | "IFCPLANE"
                | "IFCPCURVE"
                | "IFCCYLINDRICALSURFACE"
                | "IFCSURFACEOFREVOLUTION"
                | "IFCSURFACEOFLINEAREXTRUSION" => {}
                _ => todo.extend(self.document.refers_to(place).map(String::from)),
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// The arcs of an indexed curve: each lies in the circle through its three points.
    fn arcs(&self, curve: &Record, out: &mut Vec<Vector>) -> Option<()> {
        let segments = curve.said("segments");
        if !segments.contains("ARC") {
            return Some(());
        }
        let all = pairs(&self.find(curve.text("points")?)?)?;
        for part in segments.split("IFCARCINDEX").skip(1) {
            let inner = part.split_once("((")?.1.split_once(')')?.0;
            let at: Option<Vec<Vector>> = (inner.split(','))
                .map(|i| {
                    all.get(i.trim().parse::<usize>().ok()?.checked_sub(1)?)
                        .copied()
                })
                .collect();
            let [a, b, c] = at?[..] else { return None };
            let (ba, bc) = (along(a, b, -1.0), along(c, b, -1.0));
            let chord = along(c, a, -1.0);
            if dot(ba, bc) <= 0.0 {
                // At most half a circle: no farther out than half its chord.
                let far = dot(chord, chord).sqrt() / 2.0;
                about(a, far, out);
                about(c, far, out);
                continue;
            }
            let twice = 2.0 * (ba[0] * bc[1] - ba[1] * bc[0]);
            if twice.abs() < 1e-12 {
                return None;
            }
            let (p, q) = (dot(ba, ba), dot(bc, bc));
            let m = [
                (bc[1] * p - ba[1] * q) / twice,
                (ba[0] * q - bc[0] * p) / twice,
                0.0,
            ];
            about(along(b, m, 1.0), dot(m, m).sqrt(), out);
        }
        Some(())
    }
}

/// The rectangle about points of a plane.
fn flat_box(all: &[Vector]) -> Option<Vec<Vector>> {
    let span = |i: usize| {
        all.iter()
            .map(|p| p[i])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| {
                (s.0.min(v), s.1.max(v))
            })
    };
    let (x, y) = (span(0), span(1));
    (x.0.is_finite() && y.0.is_finite()).then(|| {
        vec![
            [x.0, y.0, 0.0],
            [x.1, y.0, 0.0],
            [x.1, y.1, 0.0],
            [x.0, y.1, 0.0],
        ]
    })
}

impl From<&Prism> for Drawn {
    fn from(p: &Prism) -> Drawn {
        Drawn {
            loops: vec![p.corners.clone()],
            height: (p.from, p.to),
            exact: if p.clipped { Exact::Cut } else { Exact::Yes },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_as_they_are_written() {
        assert_eq!(
            arguments("('a,b''(',$ ,(#1,#2), /* , */ .T.,'\\S\\'',2.)"),
            ["'a,b''('", "$", "(#1,#2)", "/* , */ .T.", "'\\S\\''", "2."]
        );
        assert!(arguments("()").is_empty());
        assert_eq!(word("IFCFURNISHINGELEMENT"), "furnishing element");
        assert_eq!(word("IFCSLABSTANDARDCASE"), "slab");
        assert_eq!(word("IFCSTAIRFLIGHT"), "stair flight");
    }

    /// What a file with these records gives for the item `#901`, from where to where.
    fn reach(records: &str, item: &str) -> Option<[f64; 6]> {
        let text = include_str!("../tests/files/flat-4.ifc");
        let text = text.replace("ENDSEC;\n\nEND-", &format!("{records}ENDSEC;\n\nEND-"));
        let b = Building::read(text.as_bytes()).unwrap();
        let all = b.item(item, crate::geometry::WORLD, &Shared::default(), 0)?;
        let mut out = [f64::INFINITY, f64::NEG_INFINITY].repeat(3);
        for d in all {
            for p in &d.loops[0] {
                for i in 0..2 {
                    out[2 * i] = out[2 * i].min(p[i]);
                    out[2 * i + 1] = out[2 * i + 1].max(p[i]);
                }
            }
            out[4] = out[4].min(d.height.0);
            out[5] = out[5].max(d.height.1);
        }
        Some([0, 1, 2, 3, 4, 5].map(|i| out[i].round()))
    }

    #[test]
    fn bodies_that_are_not_measured_lie_within_a_box() {
        let axes = "#900=IFCCARTESIANPOINT((10.,20.,30.));\n#901=IFCAXIS2PLACEMENT3D(#900,$,$);\n#902=IFCDIRECTION((0.,0.,1.));\n";
        for (records, box_) in [
            (
                "#910=IFCSPHERE(#901,5.);\n",
                Some([5., 15., 15., 25., 25., 35.]),
            ),
            (
                "#910=IFCRIGHTCIRCULARCYLINDER(#901,100.,2.);\n",
                Some([8., 12., 18., 22., 30., 130.]),
            ),
            (
                "#910=IFCBLOCK(#901,1.,2.,3.);\n",
                Some([10., 11., 20., 22., 30., 33.]),
            ),
            (
                "#910=IFCBOUNDINGBOX(#900,1.,2.,3.);\n",
                Some([10., 11., 20., 22., 30., 33.]),
            ),
            (
                "#911=IFCCIRCLEPROFILEDEF(.AREA.,$,$,4.);\n#910=IFCEXTRUDEDAREASOLID(#911,#901,#902,7.);\n",
                Some([6., 14., 16., 24., 30., 37.]),
            ),
            (
                "#911=IFCCARTESIANPOINT((10.,20.,90.));\n#912=IFCPOLYLINE((#900,#911));\n#910=IFCSWEPTDISKSOLID(#912,3.,$,0.,1.);\n",
                Some([7., 13., 17., 23., 27., 93.]),
            ),
            (
                "#911=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,4.);\n#912=IFCAXIS1PLACEMENT(#900,#902);\n#910=IFCREVOLVEDAREASOLID(#911,$,#912,6.28);\n",
                Some([-15., 35., -5., 45., -25., 25.]),
            ),
            (
                "#911=IFCCARTESIANPOINTLIST2D(((0.,0.),(10.,0.),(5.,5.)));\n#912=IFCINDEXEDPOLYCURVE(#911,(IFCARCINDEX((1,3,2)),IFCLINEINDEX((2,1))),$);\n#913=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#912);\n#910=IFCEXTRUDEDAREASOLID(#913,$,#902,1.);\n",
                Some([-5., 15., -5., 5., 0., 1.]),
            ),
            (
                "#911=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#900,2.,$);\n#912=IFCBLOCK(#901,1.,1.,1.);\n#913=IFCCARTESIANPOINT((0.,0.,0.));\n#914=IFCAXIS2PLACEMENT3D(#913,$,$);\n#915=IFCSHAPEREPRESENTATION(#14,'Body','CSG',(#912));\n#916=IFCREPRESENTATIONMAP(#914,#915);\n#910=IFCMAPPEDITEM(#916,#911);\n",
                Some([30., 32., 60., 62., 90., 92.]),
            ),
            ("#910=IFCSECTIONEDSPINE(#1,(),());\n", None),
        ] {
            assert_eq!(
                reach(&format!("{axes}{records}"), "#910"),
                box_,
                "{records}"
            );
        }
    }
}
