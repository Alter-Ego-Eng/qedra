//! The step that a stretch of a wall leaves, moved by itself, where it was cut from a wall in
//! line with it. Up to the thickness of the wall the two still touch. Farther, there is a gap
//! between them at the cut: it is closed by a wall that stands across there, if one does;
//! else the end of the wall in line, a piece of it as long as the wall is thick, is made
//! wider to reach the stretch.

use crate::building::{Building, Done, Record};
use crate::draft::Draft;
use crate::geometry::{Vector, dot};
use crate::number::Decimal;
use crate::units::Units;
use crate::walls::{Straight, TOUCH, open, span};

/// A gap at one end of a moved stretch, and the wall in line that closes it.
#[derive(Debug, Clone)]
pub struct Gap {
    /// The wall in line with the stretch, beyond the cut.
    pub neighbour: Record,
    /// Where the stretch ends along the wall.
    pub at: f64,
    /// Which way the neighbour lies from there along the wall: 1 or -1.
    pub away: f64,
    /// How far the stretch moved across the wall, with its sign.
    pub moved: f64,
    /// How thick the wall is.
    pub thick: f64,
}

impl Building {
    /// The gaps that a stretch, now at `now`, left by moving from `before` (its place across
    /// the wall), where no wall across closes them.
    pub fn gaps(&self, stretch: &Record, before: (f64, f64), units: &Units) -> Done<Vec<Gap>> {
        let mm = 0.001 / units.metres;
        let t = TOUCH * mm;
        let s = self.straight(stretch)?;
        let moved = s.plan.across.0 - before.0;
        let thick = before.1 - before.0;
        if moved.abs() <= thick + t {
            return Ok(Vec::new());
        }
        // The gap between the two across the wall.
        let hole = if moved > 0.0 {
            (before.1, before.0 + moved)
        } else {
            (before.1 + moved, before.0)
        };
        let mut boxes: Vec<(Record, crate::walls::Plan)> = Vec::new();
        for w in self.of_class("Wall").map(|r| self.at(r)) {
            if w.number == stretch.number {
                continue;
            }
            let Ok(prisms) = self.prisms(&w) else {
                continue;
            };
            for p in prisms
                .iter()
                .filter(|p| crate::walls::meet((p.from, p.to), s.height, t))
            {
                boxes.push((w.clone(), s.plan(open(&p.corners))));
            }
        }
        let mut out = Vec::new();
        for (low, x) in [(true, s.plan.along.0), (false, s.plan.along.1)] {
            let Some((neighbour, _)) = boxes.iter().find(|(_, p)| {
                let (a, b) = (p.across, before);
                (a.0 - b.0).abs() <= t
                    && (a.1 - b.1).abs() <= t
                    && if low {
                        (p.along.1 - x).abs() <= t
                    } else {
                        (p.along.0 - x).abs() <= t
                    }
            }) else {
                continue;
            };
            let closed = boxes.iter().any(|(w, p)| {
                w.number != neighbour.number
                    && p.along.0 - t <= x
                    && x <= p.along.1 + t
                    && p.across.0 <= hole.0 + t
                    && p.across.1 >= hole.1 - t
            });
            if !closed {
                out.push(Gap {
                    neighbour: neighbour.clone(),
                    at: x,
                    away: if low { -1.0 } else { 1.0 },
                    moved,
                    thick,
                });
            }
        }
        Ok(out)
    }
}

impl Building {
    /// How far along a wall, from `at` going `away` (1 or -1), it is free of holes: up to the first
    /// edge of a hole there, or none (infinite) where there is no hole that way.
    pub fn free_run(&self, wall: &Record, s: &Straight, at: f64, away: f64) -> Done<f64> {
        let mut run = f64::INFINITY;
        for v in self.relations(&wall.number, "Voids", "element") {
            let opening = self.get(v.said("opening"))?;
            let (from, to) = span(
                self.prisms(&opening)?
                    .iter()
                    .flat_map(|p| p.corners.iter().map(|c| dot(*c, s.way))),
            );
            let (near, far) = if away > 0.0 { (from, to) } else { (-to, -from) };
            let here = away * at;
            // Where a hole is across the place itself, nothing is free.
            if far > here {
                run = run.min((near - here).max(0.0));
            }
        }
        Ok(run)
    }
}

impl Draft<'_> {
    /// Makes a wall wider across itself by `by` (negative: on the lower side), as a wall that
    /// ends at another is made longer.
    pub fn grow_across(&mut self, w: &Record, across: Vector, by: Decimal) -> Done<()> {
        let b = self.building;
        let (r, item) = b.one_body(w)?;
        let frame = b.placement(w.text("placement"))?;
        let body = b.body(&item.number, frame)?;
        let Some((k, s)) =
            (0..3).find_map(|k| Some((k, crate::geometry::parallel(body.solid.axes[k], across)?)))
        else {
            return crate::building::refuse(format!(
                "the {} is not at a right angle to the stretch",
                w.called()
            ));
        };
        let zero = Decimal::ZERO;
        let ends = match (by.value() > 0.0, s > 0.0) {
            (true, true) => (zero, by),
            (true, false) => (by.negative(), zero),
            (false, true) => (by, zero),
            (false, false) => (zero, by.negative()),
        };
        self.reshape(w, &r, &body, k, ends)?;
        self.left_as_drawn(w)
    }
}
