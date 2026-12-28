//! What is left as it was where something moved or changed its size: every thing whose body
//! touches the space that changed, and does not simply go on past it, is told.

use std::collections::BTreeSet;

use crate::building::{Building, Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::{Vector, cross, dot, parallel};
use crate::openings::{Hole, Move, UP, stretches};
use crate::plates::strips;
use crate::reach::{Drawn, Exact, Shared};
use crate::units::Units;
use crate::walls::{Moving, Span, TOUCH, meet, open, span};

/// A thing this close before a hole stands in front of it, in millimetres.
const FRONT: f64 = 100.0;

/// A place that changed: a box, by the direction the change went.
#[derive(Debug, Clone, Copy)]
struct Zone {
    /// Two directions in plan at a right angle, and from where to where along each.
    way: Vector,
    across: Vector,
    along: Span,
    over: Span,
    height: Span,
    goes: Goes,
}

/// Which way the change went.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Goes {
    /// Along `across`.
    Across,
    Up,
}

/// The part of an outline within a rectangle, by cutting it along each side in turn.
fn cut(outline: &[(f64, f64)], along: Span, over: Span) -> f64 {
    let mut all = outline.to_vec();
    let sides: [(bool, f64, f64); 4] = [
        (true, along.0, 1.0),
        (true, along.1, -1.0),
        (false, over.0, 1.0),
        (false, over.1, -1.0),
    ];
    for (first, limit, sign) in sides {
        let within = |p: (f64, f64)| (if first { p.0 } else { p.1 } - limit) * sign;
        let mut left = Vec::new();
        for i in 0..all.len() {
            let (a, b) = (all[i], all[(i + 1) % all.len()]);
            let (x, y) = (within(a), within(b));
            if x >= 0.0 {
                left.push(a);
            }
            if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) {
                let t = x / (x - y);
                left.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
        }
        all = left;
    }
    let n = all.len();
    let twice: f64 = (0..n)
        .map(|i| all[i].0 * all[(i + 1) % n].1 - all[(i + 1) % n].0 * all[i].1)
        .sum();
    (twice / 2.0).abs()
}

fn wider(x: Span, by: f64) -> Span {
    (x.0 - by, x.1 + by)
}

impl Zone {
    /// The outlines of a part as pairs, the box about it where only that is known.
    fn seen(&self, d: &Drawn) -> Vec<Vec<(f64, f64)>> {
        let pair = |p: &Vector| (dot(*p, self.way), dot(*p, self.across));
        if d.exact != Exact::Points {
            let all = d.loops.iter();
            return all.map(|l| open(l).iter().map(pair).collect()).collect();
        }
        let u = span(d.loops[0].iter().map(|p| pair(p).0));
        let v = span(d.loops[0].iter().map(|p| pair(p).1));
        vec![vec![(u.0, v.0), (u.1, v.0), (u.1, v.1), (u.0, v.1)]]
    }

    /// Whether a part is within the rectangle `along` × `over`, by more than a trace.
    fn covers(&self, d: &Drawn, along: Span, over: Span, mm: f64) -> bool {
        cut(&self.seen(d)[0], along, over) > mm * mm
    }

    /// Whether a part of a body touches the place and is not the same all along the way the
    /// change went. One that is the same there meets as much as before.
    fn met(&self, d: &Drawn, mm: f64) -> bool {
        let t = TOUCH * mm;
        if !meet(d.height, wider(self.height, t), 0.0) {
            return false;
        }
        let (along, over) = (wider(self.along, 2.0 * t), wider(self.over, 2.0 * t));
        let near = self.covers(d, along, over, mm);
        let exact = match d.exact {
            Exact::Yes => true,
            Exact::Along(w) => self.goes == Goes::Across && parallel(w, self.across).is_some(),
            Exact::Cut | Exact::Points => false,
        };
        if !exact {
            return near;
        }
        if self.goes == Goes::Up {
            let ends = wider(self.height, t);
            let within = |x: f64| x >= ends.0 && x <= ends.1;
            return near && (within(d.height.0) || within(d.height.1));
        }
        self.seen(d).iter().any(|l| {
            let n = l.len();
            (0..n).any(|i| length_along(l[i], l[(i + 1) % n], along, over) > t / 2.0)
        })
    }
}

/// How far the part of a line within a rectangle goes along it.
fn length_along(a: (f64, f64), b: (f64, f64), along: Span, over: Span) -> f64 {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (x, y, s) in [(a.0, b.0, along), (a.1, b.1, over)] {
        let d = y - x;
        if d.abs() < 1e-12 {
            if x < s.0 || x > s.1 {
                return 0.0;
            }
            continue;
        }
        let (p, q) = ((s.0 - x) / d, (s.1 - x) / d);
        from = from.max(p.min(q));
        to = to.min(p.max(q));
    }
    if to <= from {
        return 0.0;
    }
    ((b.0 - a.0) * (to - from)).abs()
}

/// What is said besides, of a body that is not a plain one.
fn how(d: &Drawn) -> &'static str {
    match d.exact {
        Exact::Points => "; only how far it reaches was looked at, not its form",
        Exact::Cut => "; its body is cut or curved, and was taken whole",
        Exact::Yes | Exact::Along(_) => "",
    }
}

impl Building {
    /// The storey a thing is in, itself or by the whole it is a part of.
    fn storey(&self, number: &str) -> Option<String> {
        let mut at = number.to_string();
        for _ in 0..50 {
            if self.find(&at)?.class == "Storey" {
                return Some(at);
            }
            let up = |class: &str, through: &str, to: &str| {
                let all = self.relations(&at, class, through);
                all.first().map(|r| r.said(to).to_string())
            };
            at = up("Contained", "objects", "structure")
                .or_else(|| up("Aggregates", "parts", "whole"))
                .or_else(|| up("Fills", "element", "opening"))
                .or_else(|| up("Voids", "opening", "element"))?;
        }
        None
    }

    /// Whether a thing is in the storey of another or the next above, as far as the file says.
    fn is_near(&self, thing: &str, other: &str) -> bool {
        let (Some(a), Some(b)) = (self.storey(thing), self.storey(other)) else {
            return true;
        };
        let level = |n: &str| -> Option<f64> {
            let r = self.find(n)?;
            match self.number_of(&r, "elevation") {
                Ok(x) => Some(x),
                Err(_) => Some(self.placement(r.text("placement")).ok()?.origin[2]),
            }
        };
        let (Some(mine), Some(base)) = (level(&a), level(&b)) else {
            return true;
        };
        let above = (self.of_class("Storey"))
            .filter_map(|r| level(&self.at(r).number))
            .filter(|x| *x > base)
            .fold(f64::INFINITY, f64::min);
        a == b || mine == base || mine == above
    }

    /// The parts of a thing and of the holes in it.
    fn with_holes(&self, t: &Record, shared: &Shared) -> Result<(Vec<Drawn>, Vec<Drawn>), String> {
        let body = self.drawn(t, shared)?;
        let mut holes = Vec::new();
        for v in self.relations(&t.number, "Voids", "element") {
            if let Some(o) = self.find(v.said("opening")) {
                holes.extend(self.drawn(&o, shared)?);
            }
        }
        Ok((body, holes))
    }
}

impl Draft<'_> {
    /// Tells what is beside, in, on or under a wall that moved and did not go with it.
    pub fn beside_wall(&mut self, m: &Moving, by: f64, units: &Units, shared: &Shared) -> Done<()> {
        let b = self.building;
        let mm = 0.001 / units.metres;
        let t = TOUCH * mm;
        let s = &m.straight;
        let (a, c) = (s.plan.along, s.plan.across);
        let zone = |along: Span, over: Span, height: Span| Zone {
            way: s.way,
            across: s.across,
            along,
            over,
            height,
            goes: Goes::Across,
        };
        let swept = (c.0 + by.min(0.0), c.1 + by.max(0.0));
        let wall = zone(a, swept, s.height);
        // What changed with the wall, each by its name.
        let mut further: Vec<(String, Zone)> = Vec::new();
        for (w, upper) in &m.ending {
            for p in b.prisms(w)? {
                let plan = s.plan(open(&p.corners));
                let end = if *upper { plan.across.1 } else { plan.across.0 };
                let strip = (end + by.min(0.0), end + by.max(0.0));
                further.push((w.called(), zone(plan.along, strip, (p.from, p.to))));
            }
        }
        for beside in m.rooms.iter().chain(&m.plates) {
            for (along, over) in strips(beside, s, by) {
                let height = (beside.prism.from, beside.prism.to);
                further.push((beside.thing.called(), zone(along, over, height)));
            }
        }
        let mut changed: BTreeSet<String> = (m.rooms.iter().chain(&m.plates))
            .map(|x| x.thing.number.clone())
            .chain(m.ending.iter().map(|w| w.0.number.clone()))
            .collect();
        changed.insert(m.wall.number.clone());
        for v in b.relations(&m.wall.number, "Voids", "element") {
            for f in b.relations(v.said("opening"), "Fills", "opening") {
                changed.insert(f.said("element").to_string());
            }
        }
        for r in b.drawn_things() {
            if r.class == "Opening" || changed.contains(&r.number) {
                continue;
            }
            let (body, holes) = match b.with_holes(&r, shared) {
                Ok(d) => d,
                Err(why) => {
                    if b.is_near(&r.number, &m.wall.number) {
                        self.uncertain(
                            &r.number,
                            format!(
                                "whether it is where the wall was or is now was not measured: {why}"
                            ),
                        );
                    }
                    continue;
                }
            };
            let solid = |z: &Zone, d: &Drawn| {
                // Over and under a room there is always something.
                r.class != "Space" || meet(d.height, z.height, t)
            };
            let touches = |z: &Zone| {
                let one = body.iter().find(|d| solid(z, d) && z.met(d, mm));
                one.or_else(|| {
                    let hole = holes.iter().any(|d| z.met(d, mm));
                    let there = |d: &&Drawn| meet(d.height, wider(z.height, t), 0.0);
                    hole.then(|| body.iter().find(there)).flatten()
                })
            };
            let why = if let Some(d) = touches(&wall) {
                let why = match m.stay.get(&r.number) {
                    Some(why) => {
                        format!("an edge of it is at the wall that moved, and it stays: {why}")
                    }
                    None => at_the_wall(&wall, d, c, by, mm, &r),
                };
                why + how(d)
            } else if let Some((name, d)) =
                (further.iter()).find_map(|(name, z)| Some((name, touches(z)?)))
            {
                format!(
                    "it touches the {name} where that became larger or smaller{}",
                    how(d)
                )
            } else {
                continue;
            };
            self.uncertain(&r.number, why);
        }
        Ok(())
    }

    /// Tells what is where a hole became larger or smaller; refused where a wall
    /// meets its wall there from inside.
    pub fn beside_hole(
        &mut self,
        hole: &Hole,
        by: Move,
        units: &Units,
        shared: &Shared,
    ) -> Done<()> {
        let b = self.building;
        let mm = 0.001 / units.metres;
        let t = TOUCH * mm;
        let across = cross(UP, hole.wide);
        let solid = hole.body.solid;
        let mut depth = solid.extent(across).map_or(hole.depth, |e| (e.0, e.1));
        // As thick as the wall is there.
        if let Ok(prisms) = &hole.prisms {
            for s in stretches(prisms, solid.middle(), across, t) {
                if meet(s, depth, 0.0) {
                    depth = (depth.0.min(s.0), depth.1.max(s.1));
                }
            }
        }
        let old = if by.upwards { hole.height } else { hole.width };
        let new = (old.0 + by.from.value(), old.1 + by.to.value());
        // Along the wall is the way the change goes, or up.
        let zone = |x: Span| match by.upwards {
            true => Zone {
                way: across,
                across: hole.wide,
                along: depth,
                over: hole.width,
                height: x,
                goes: Goes::Up,
            },
            false => Zone {
                way: across,
                across: hole.wide,
                along: depth,
                over: x,
                height: hole.height,
                goes: Goes::Across,
            },
        };
        let strips: Vec<(Zone, bool)> =
            [(old.0, new.0, new.0 < old.0), (old.1, new.1, new.1 > old.1)]
                .into_iter()
                .filter(|(a, b, _)| a != b)
                .map(|(a, b, larger)| (zone((a.min(b), a.max(b))), larger))
                .collect();
        let before = zone(old);
        // Real contact with the front or the back of the place, not only at its rim.
        let front = |z: &Zone, d: &Drawn, far: f64| {
            let rim = |x: Span| {
                let r = t.min((x.1 - x.0) / 4.0);
                (x.0 + r, x.1 - r)
            };
            meet(d.height, rim(z.height), 0.0) && z.covers(d, wider(z.along, far), rim(z.over), mm)
        };
        let host = hole.wall.as_ref().map(|w| w.number.clone());
        for r in b.drawn_things() {
            if matches!(r.class.as_str(), "Opening" | "Space")
                || r.number == hole.element.number
                || Some(&r.number) == host.as_ref()
            {
                continue;
            }
            let (body, holes) = match b.with_holes(&r, shared) {
                Ok(d) => d,
                Err(why) => {
                    if b.is_near(&r.number, &hole.element.number) {
                        self.uncertain(
                            &r.number,
                            format!("whether it is where the hole changed was not measured: {why}"),
                        );
                    }
                    continue;
                }
            };
            for (z, larger) in &strips {
                let in_front = body.iter().find(|d| front(z, d, FRONT * mm));
                let wall_there = *larger
                    && r.class == "Wall"
                    && body
                        .iter()
                        .any(|d| d.exact != Exact::Points && front(z, d, 2.0 * t))
                    && !body.iter().any(|d| front(&before, d, 2.0 * t));
                if wall_there {
                    return refuse(format!(
                        "the {} would reach the {}, which meets its wall there",
                        hole.element.called(),
                        r.called()
                    ));
                }
                let any = body.iter().find(|d| z.met(d, mm));
                let any = any.or_else(|| {
                    let there = |d: &&Drawn| meet(d.height, wider(z.height, t), 0.0);
                    let hole = holes.iter().any(|d| z.met(d, mm));
                    hole.then(|| body.iter().find(there)).flatten()
                });
                let (d, why) = match (in_front, any, larger) {
                    (Some(d), _, true) => (
                        d,
                        "it is in the part of the hole that is new, or in front of it",
                    ),
                    (Some(d), _, false) => (
                        d,
                        "it is in the part of the hole that is closed now, or in front of it",
                    ),
                    (None, Some(d), true) => (d, "it ends at the part of the hole that is new"),
                    (None, Some(d), false) => {
                        (d, "it ends at the part of the hole that is closed now")
                    }
                    _ => continue,
                };
                self.uncertain(&r.number, why.to_string() + how(d));
                break;
            }
        }
        Ok(())
    }
}

/// Where a thing is that touches the place of a wall that moved from `old` by `by`.
fn at_the_wall(z: &Zone, d: &Drawn, old: Span, by: f64, mm: f64, r: &Record) -> String {
    let t = TOUCH * mm;
    let new = (old.0 + by, old.1 + by);
    let over = if d.height.0 >= z.height.1 - t {
        Some("lies on")
    } else if d.height.1 <= z.height.0 + t {
        Some("is under")
    } else {
        None
    };
    if r.class == "Space" {
        return "a side of it is where the wall was or is now, and it was not changed".into();
    }
    if let Some(how) = over {
        return format!(
            "it {how} the wall that moved, ends or has an edge where the wall was or is now, and stays as it was"
        );
    }
    let inside = |x: Span| z.covers(d, wider(z.along, -t), wider(x, -t), mm);
    let beside = |x: Span| z.covers(d, wider(z.along, 2.0 * t), wider(x, 2.0 * t), mm);
    match (inside(old), inside(new), beside(old), beside(new)) {
        (true, true, ..) => {
            "it was in the wall that moved, and stays in its place, only partly in the wall now"
        }
        (_, true, ..) => "it stands where the wall is now",
        (true, ..) => "it was in the wall, which has moved away",
        (_, _, true, true) => "it touches an end of the wall, which moved along it",
        (_, _, true, _) => "it stood against the wall, which has moved away",
        (_, _, _, true) => "the wall now stands against it",
        _ => "it stands where the wall passed, and is on the other side of it now",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_on_past_a_place_is_the_same_there() {
        // The wall was from 0 to 100 and is from 200 to 300, 1000 long.
        let zone = Zone {
            way: [1.0, 0.0, 0.0],
            across: [0.0, 1.0, 0.0],
            along: (0.0, 1000.0),
            over: (0.0, 300.0),
            height: (0.0, 2700.0),
            goes: Goes::Across,
        };
        let part = |x: Span, y: Span, height: Span| Drawn {
            loops: vec![vec![
                [x.0, y.0, 0.0],
                [x.1, y.0, 0.0],
                [x.1, y.1, 0.0],
                [x.0, y.1, 0.0],
            ]],
            height,
            exact: Exact::Yes,
        };
        let floor = (-200.0, 0.0);
        for (d, met) in [
            // A floor under all, under half the length, and one that ends under the wall.
            (part((-900.0, 1900.0), (-900.0, 900.0), floor), false),
            (part((-900.0, 500.0), (-900.0, 900.0), floor), false),
            (part((-900.0, 1900.0), (-900.0, 50.0), floor), true),
            // One that ends at the face the wall had, and one a hand further.
            (part((-900.0, 1900.0), (-900.0, 0.0), floor), true),
            (part((-900.0, 1900.0), (-900.0, -50.0), floor), false),
            // A floor too low to touch.
            (
                part((-900.0, 1900.0), (-900.0, 50.0), (-200.0, -100.0)),
                false,
            ),
            // A wall it ends at; a column there.
            (
                part((1000.0, 1300.0), (-900.0, 900.0), (0.0, 2700.0)),
                false,
            ),
            (part((1000.0, 1300.0), (0.0, 300.0), (0.0, 2700.0)), true),
            (part((1004.0, 1300.0), (100.0, 200.0), (0.0, 2700.0)), true),
            // A beam across, a beam along, a cupboard.
            (
                part((400.0, 600.0), (-900.0, 900.0), (2700.0, 3000.0)),
                false,
            ),
            (part((-900.0, 1900.0), (0.0, 100.0), (2700.0, 3000.0)), true),
            (part((400.0, 600.0), (150.0, 700.0), (0.0, 900.0)), true),
            (part((400.0, 600.0), (350.0, 700.0), (0.0, 900.0)), false),
        ] {
            assert_eq!(zone.met(&d, 1.0), met, "{d:?}");
            let box_ = Drawn {
                exact: Exact::Points,
                ..d.clone()
            };
            assert!(!met || zone.met(&box_, 1.0), "{d:?}");
        }
        // The place of a head raised from 2100 to 2300.
        let up = Zone {
            height: (2100.0, 2300.0),
            goes: Goes::Up,
            ..zone
        };
        for (height, met) in [
            ((2100.0, 2400.0), true),
            ((2300.0, 2600.0), true),
            ((0.0, 2700.0), false),
            ((2400.0, 2600.0), false),
        ] {
            assert_eq!(up.met(&part((0.0, 1000.0), (0.0, 300.0), height), 1.0), met);
        }
    }
}
