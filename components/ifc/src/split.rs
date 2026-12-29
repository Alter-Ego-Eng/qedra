//! A wall cut in two across its length. The part at its start keeps the element,
//! with its identity; the rest is a new element made from it, with an identity of
//! its own and the same type, material, properties and place in the building. Its
//! holes, and what fills them, go to the part they are in. Made only for a wall
//! that is one plain box, where no hole is cut by the cut: anything else is refused.
//! Nothing else moves, so nothing else changes; only what said the whole wall is
//! told.

use crate::building::{Building, Done, Record, refuse};
use crate::draft::{Draft, in_list};
use crate::geometry::{dot, parallel};
use crate::number::Decimal;
use crate::units::Units;
use crate::walls::{LEAST, Straight, open, span, units_touch};

/// A wall, where it is cut, and the holes of each part.
#[derive(Debug, Clone)]
pub struct Splitting {
    pub wall: Record,
    pub straight: Straight,
    /// The axis of its drawing that it runs along.
    k: usize,
    /// Whether its start is at the low end of that axis.
    start_is_low: bool,
    /// How long it is, in the unit of the file.
    length: f64,
    /// How far from its start it is cut.
    at: Decimal,
    /// Which way its start is along `straight.way`: 1, or -1.
    forward: f64,
    /// The holes of the wall.
    holes: usize,
    /// Those of the part that is new, at its end.
    second: Vec<Record>,
}

impl Building {
    /// How many millimetres from the start of a wall a place along it is, as `splitting`
    /// counts them.
    pub fn from_start(
        &self,
        wall: &Record,
        straight: &Straight,
        x: f64,
        units: &Units,
    ) -> Done<i64> {
        let frame = self.placement(wall.text("placement"))?;
        let local = frame.local(straight.way);
        let main = if local[0].abs() > 1e-9 {
            local[0]
        } else {
            local[1]
        };
        let (low, high) = straight.plan.along;
        let far = if main < 0.0 { high - x } else { x - low };
        Ok(units.mm(far).round() as i64)
    }

    /// A wall cut `at_mm` from its start, or why it is not: the start is the end met
    /// first along the x axis of the placement of the wall, or along its y axis for a
    /// wall that runs across the x axis.
    pub fn splitting(&self, wall: &Record, at_mm: i64, units: &Units) -> Done<Splitting> {
        let who = wall.called();
        let straight = self.straight(wall)?;
        let (_, item) = self.one_body(wall)?;
        let frame = self.placement(wall.text("placement"))?;
        let body = self.body(&item.number, frame)?;
        let Some((.., k)) = body.solid.extent(straight.way) else {
            return refuse(format!(
                "the {who} does not run along an axis of its drawing"
            ));
        };
        let sign = parallel(body.solid.axes[k], straight.way).unwrap_or(1.0);
        let local = frame.local(straight.way);
        let main = if local[0].abs() > 1e-9 {
            local[0]
        } else {
            local[1]
        };
        let forward = if main < 0.0 { -1.0 } else { 1.0 };
        let (low, high) = straight.plan.along;
        let length = high - low;
        let at = units.of_mm(at_mm)?;
        let (long, near) = (units.mm(length), at_mm as f64);
        if near < LEAST || long - near < LEAST {
            return refuse(format!(
                "cut {at_mm} mm from its start, a part of the {who} would be less than {LEAST} mm long, \
                 and it is {} mm long",
                units.said(length)
            ));
        }
        let cut = if forward > 0.0 {
            low + at.value()
        } else {
            high - at.value()
        };
        let touch = units_touch(units);
        let mut second = Vec::new();
        let voids = self.relations(&wall.number, "Voids", "element");
        let holes = voids.len();
        for v in voids {
            let opening = self.get(v.said("opening"))?;
            let prisms = self.prisms(&opening)?;
            let (from, to) = span(
                prisms
                    .iter()
                    .flat_map(|p| p.corners.iter().map(|c| dot(*c, straight.way))),
            );
            if from < cut - touch && to > cut + touch {
                return refuse(format!(
                    "the {} is cut by the cut, {at_mm} mm from the start of the wall: \
                     cut where there is no hole",
                    opening.called()
                ));
            }
            let middle = (from + to) / 2.0;
            if (forward > 0.0) == (middle > cut) {
                second.push(opening);
            }
        }
        Ok(Splitting {
            wall: wall.clone(),
            straight,
            k,
            start_is_low: (forward > 0.0) == (sign > 0.0),
            length,
            at,
            forward,
            holes,
            second,
        })
    }
}

impl Draft<'_> {
    /// Cuts the wall; the number of the new one.
    pub fn split_wall(&mut self, s: &Splitting, units: &Units) -> Done<String> {
        let b = self.building;
        let w = &s.wall;
        let (r, item) = b.one_body(w)?;
        let Some(own) = w.text("placement") else {
            return refuse(format!(
                "the {} has no placement that is read here",
                w.called()
            ));
        };
        let frame = b.placement(Some(own))?;
        let body = b.body(&item.number, frame)?;
        let new = self.copy(&w.number)?;
        let place = self.copy(own)?;
        self.set(&new, "placement", place.clone().into());
        let Some(rest) = Decimal::near(s.length - s.at.value()) else {
            return refuse("a number of the file has too many digits");
        };
        let zero = Decimal::ZERO;
        // In the direction of the axis the wall runs along: what each part leaves of
        // its two ends.
        let (first, last) = if s.start_is_low {
            ((zero, rest.negative()), (s.at, zero))
        } else {
            ((rest, zero), (zero, s.at.negative()))
        };
        // The new part first: the drawing it copies is then the old one.
        let made = self.get(&new)?;
        self.reshape(&made, &r, &body, s.k, last)?;
        // A drawing of the whole belongs to one wall: the other ways it is drawn (its axis, its
        // box) are copied for the new part, as they were.
        let shape = self.get(&new)?.said("shape").to_string();
        for n in self.get(&shape)?.list("representations") {
            if b.document.find(&n).is_some() {
                let copy = self.own(&shape, &n)?;
                self.uncertain(
                    &copy,
                    format!(
                        "it draws the whole {} (its axis or its box), as {n} does: not cut",
                        w.called()
                    ),
                );
            }
        }
        // What the new part uses of the drawing is not seen as used by the file: it is copied.
        self.apart = true;
        let done = self.reshape(w, &r, &body, s.k, first);
        self.apart = false;
        done?;

        // Its holes, and what is in them.
        for opening in &s.second {
            for v in b.relations(&w.number, "Voids", "element") {
                if v.said("opening") == opening.number {
                    self.redirect(&v.number, &w.number, &new)?;
                }
            }
            self.rehome(opening, own, &place)?;
            for f in b.relations(&opening.number, "Fills", "opening") {
                self.rehome(&b.get(f.said("element"))?, own, &place)?;
            }
        }

        // What says the wall has the new one too.
        for at in b.referrers(&w.number) {
            let rel = b.at(at);
            let field = match rel.class.as_str() {
                "Contained" | "Typed" => Some("objects"),
                "Defines" => {
                    let set = b.get(rel.said("definition"))?;
                    (set.class != "QuantitySet").then_some("objects")
                }
                "Aggregates" if rel.list("parts").contains(&w.number) => Some("parts"),
                "Aggregates" => {
                    self.uncertain(
                        &rel.number,
                        format!(
                            "the {} is a whole of parts, which stay with the first part only",
                            w.called()
                        ),
                    );
                    None
                }
                "Other" => {
                    if let Some(text) = in_list(rel.said("content"), &w.number, &new) {
                        self.set(&rel.number, "content", text.into());
                    }
                    None
                }
                _ => None,
            };
            if let Some(field) = field {
                let mut all = rel.list(field);
                if let Some(place) = all.iter().position(|n| *n == w.number) {
                    all.insert(place + 1, new.clone());
                    self.set(&rel.number, field, all.into());
                }
            }
        }
        self.made_cut(w, &s.straight, units)?;
        let name = made.said("name");
        self.uncertain(
            &new,
            format!(
                "it was made from the {}: its name{}, its tag and its properties are those of the whole wall, \
                 and it has no quantities",
                w.called(),
                if name.is_empty() { "" } else { " (the same)" }
            ),
        );
        Ok(new)
    }

    /// A thing that stood in the placement of the wall stands in the one of the new part, which
    /// is at the same place.
    fn rehome(&mut self, thing: &Record, old: &str, new: &str) -> Done<()> {
        let Some(p) = thing.text("placement") else {
            return Ok(());
        };
        if self.building.expect(p, "Placement")?.text("parent") == Some(old) {
            // Where only the thing and the placements within this one stand in it, it is the
            // placement that moves to the new part, with all that is in it; a copy would
            // leave those within it in the old part.
            let b = self.building;
            let alone = b.referrers(p).iter().all(|&r| {
                b.document.class(r) == "Placement"
                    || b.document.id(r) == Some(thing.number.as_str())
            });
            if alone {
                self.set(p, "parent", new.into());
            } else {
                let own = self.own(&thing.number, p)?;
                self.set(&own, "parent", new.into());
            }
        }
        Ok(())
    }
}

impl Splitting {
    /// Whether the file edited has the two parts where they were asked to be.
    pub fn came_out(&self, after: &Building, new: &str, units: &Units) -> Done<bool> {
        let near =
            |a: f64, b: f64| units.mm((a - b).abs()) <= 1e-3 || (a - b).abs() <= a.abs() * 1e-12;
        let along = |n: &str| -> Done<(f64, f64)> {
            let all = after.prisms(&after.get(n)?)?;
            Ok(self.straight.plan(open(&all[0].corners)).along)
        };
        let old = self.straight.plan.along;
        let (a, b) = (along(&self.wall.number)?, along(new)?);
        let at = self.at.value();
        let (start, end) = if self.forward > 0.0 {
            ((old.0, old.0 + at), (old.0 + at, old.1))
        } else {
            ((old.1 - at, old.1), (old.0, old.1 - at))
        };
        let mut right = near(a.0, start.0) && near(a.1, start.1);
        right &= near(b.0, end.0) && near(b.1, end.1);
        // Each hole is in one of them, and all are there.
        let holes = |n: &str| after.relations(n, "Voids", "element").len();
        right &= holes(new) == self.second.len();
        right &= holes(&self.wall.number) + holes(new) == self.holes;
        Ok(right)
    }
}
