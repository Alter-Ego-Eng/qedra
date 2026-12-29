//! A room beside a wall, or a floor or ceiling that ends at it: which corners of its outline
//! go with the wall, and the corners to add where its side runs past the wall.

use crate::building::Record;
use crate::geometry::{Prism, Vector, along, dot};
use crate::walls::Straight;

/// A room beside the wall, or a floor or ceiling that ends at it: which corners of its
/// outline go with the wall.
#[derive(Debug, Clone)]
pub struct Beside {
    pub thing: Record,
    pub prism: Prism,
    pub corners: Vec<usize>,
    /// Corners to add to sides that run past the wall, so that only the part along it goes.
    pub notches: Vec<Notch>,
}

/// What a room has on the wall: the corners that go, where it is across the wall, and the
/// corners to add.
pub struct Side {
    pub moved: Vec<usize>,
    pub middle: f64,
    pub notches: Vec<Notch>,
}

/// The corners added to the side of an outline that starts at corner `edge`, in the order
/// from there: where along the wall each is, and whether it goes with the wall.
#[derive(Debug, Clone)]
pub struct Notch {
    pub edge: usize,
    pub points: Vec<(f64, bool)>,
}

impl Beside {
    /// The outline with the corners that the notches add, and which of them go with the wall.
    pub fn expanded(&self, s: &Straight) -> (Vec<Vector>, Vec<bool>) {
        let (mut out, mut go) = (Vec::new(), Vec::new());
        for (i, p) in self.prism.corners.iter().enumerate() {
            out.push(*p);
            go.push(self.corners.contains(&i));
            for n in self.notches.iter().filter(|n| n.edge == i) {
                for (u, goes) in &n.points {
                    out.push(along(*p, s.way, *u - dot(*p, s.way)));
                    go.push(*goes);
                }
            }
        }
        (out, go)
    }

    /// The corners that go with the wall.
    pub fn on_the_wall(&self, s: &Straight) -> Vec<Vector> {
        let (all, go) = self.expanded(s);
        all.into_iter()
            .zip(go)
            .filter(|c| c.1)
            .map(|c| c.0)
            .collect()
    }

    /// The outline with the wall moved by `by`.
    pub fn moved(&self, s: &Straight, by: f64) -> Vec<Vector> {
        let (mut new, go) = self.expanded(s);
        for (c, goes) in new.iter_mut().zip(go) {
            if goes {
                *c = along(*c, s.across, by);
            }
        }
        new
    }

    /// Whether every side still goes the way it went, and is long enough.
    pub fn keeps_its_form(&self, s: &Straight, new: &[Vector], least: f64) -> bool {
        let old = &self.expanded(s).0;
        let n = old.len();
        (0..n).all(|i| {
            let side = |c: &[Vector]| along(c[(i + 1) % n], c[i], -1.0);
            let (a, b) = (side(old), side(new));
            let (was, is) = (dot(a, a).sqrt(), dot(b, b).sqrt());
            let turned = dot(a, b) <= 0.0;
            // A side that was no length yet (where a corner was added) is a step now.
            was < 1e-9 || (!turned && ((was - is).abs() < 1e-9 * was.max(1.0) || is >= least))
        })
    }
}
