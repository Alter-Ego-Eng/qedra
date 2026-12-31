//! The stretch of a wall that a room borders, found so that it can be cut out and moved by
//! itself: where the room's side begins and ends along the wall. A wall that stands across at
//! an end stays where it is, with its foot.

use crate::beside::Side;
use crate::building::{Building, Done, Record, refuse};
use crate::geometry::dot;
use crate::units::Units;
use crate::walls::{FINISH, LEAST, TOUCH, meet, open, span};

/// Where a wall is cut to move the stretch beside a room, in millimetres from its start,
/// in ascending order; none when the room borders all of it.
#[derive(Debug, Clone)]
pub struct Cuts {
    pub at: Vec<i64>,
    /// Which part of the wall, counting from its start, is the stretch once it is cut: 0 is
    /// the wall as it was, 1 the part cut off first.
    pub part: usize,
}

impl Building {
    pub fn stretch_cuts(
        &self,
        wall: &Record,
        toward: &Record,
        away_from: Option<&Record>,
        units: &Units,
    ) -> Done<Cuts> {
        let who = wall.called();
        let mm = 0.001 / units.metres;
        let straight = self.straight(wall)?;
        let band = straight.plan.across;
        let near = (band.0 - FINISH * mm, band.1 + FINISH * mm);
        // Where a room's side lies along the wall.
        let side = |room: &Record| -> Done<Option<(f64, f64)>> {
            let mut found: Option<(f64, f64)> = None;
            for prism in self.prisms(room)? {
                if !meet((prism.from, prism.to), straight.height, TOUCH * mm) {
                    continue;
                }
                let corners = open(&prism.corners);
                let Some(Side { moved, .. }) =
                    self.sides(room, corners, &straight, near, mm, false)?
                else {
                    continue;
                };
                let (lo, hi) = span(moved.iter().map(|i| dot(corners[*i], straight.way)));
                let (a, b) = found.unwrap_or((lo, hi));
                found = Some((a.min(lo), b.max(hi)));
            }
            Ok(found)
        };
        let Some(mut stretch) = side(toward)? else {
            return refuse(format!("the {who} is not beside the {}", toward.called()));
        };
        // Where two rooms are named, the stretch is the border they share.
        if let Some(from) = away_from {
            let Some(other) = side(from)? else {
                return refuse(format!("the {who} is not beside the {}", from.called()));
            };
            stretch = (stretch.0.max(other.0), stretch.1.min(other.1));
            if stretch.1 - stretch.0 < LEAST * mm {
                return refuse(format!(
                    "the {} and the {} have no border along the {who}",
                    toward.called(),
                    from.called()
                ));
            }
        }
        let (lo, hi) = stretch;
        let (start, end) = straight.plan.along;
        // The stretch is the border itself: a wall across that ends at the wall there stays
        // where it is, and the foot of it stays wall between the rooms.
        let mut cuts: Vec<f64> = Vec::new();
        if lo - start > LEAST * mm {
            cuts.push(lo);
        }
        if end - hi > LEAST * mm {
            cuts.push(hi);
        }
        // A cut at an end of the wall is no cut.
        cuts.retain(|c| *c - start > LEAST * mm && end - *c > LEAST * mm);
        let mut at = Vec::new();
        for x in &cuts {
            at.push(self.from_start(wall, &straight, *x, units)?);
        }
        at.sort_unstable();
        let middle = self.from_start(wall, &straight, (lo + hi) / 2.0, units)?;
        let part = at.iter().filter(|c| **c < middle).count();
        Ok(Cuts { at, part })
    }
}
