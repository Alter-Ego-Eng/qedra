//! Floors, ceilings and roof plates that end at a wall that moves: they end at it again.
//! Only where it is sure that the wall is why they end there; else the reason why they
//! stay is kept, to be told.

use crate::building::{Building, Record};
use crate::geometry::{Prism, Vector, dot};
use crate::reach::{Drawn, Exact, Shared, arguments};
use crate::walls::{
    Beside, FINISH, LEAST, Moving, Plan, Span, Straight, TOUCH, meet, open, span, units_said,
};

/// The kinds that lie flat and end at walls.
const FLAT: [&str; 3] = ["IFCSLAB", "IFCROOF", "IFCCOVERING"];

/// A side of an outline that runs along the wall: from where to where, and where across.
#[derive(Debug, Clone, Copy)]
struct Side {
    along: Span,
    at: f64,
}

/// The sides of an outline that run along the wall within `band`, with their corners.
fn sides(corners: &[Vector], s: &Straight, band: Span) -> Vec<(Side, [usize; 2])> {
    let n = corners.len();
    (0..n)
        .filter_map(|i| {
            let ends = [i, (i + 1) % n];
            let [a, b] = ends.map(|i| (dot(corners[i], s.way), dot(corners[i], s.across)));
            let runs = (a.0 - b.0).abs() > (a.1 - b.1).abs();
            let within = |x: f64| x >= band.0 && x <= band.1;
            let side = Side {
                along: (a.0.min(b.0), a.0.max(b.0)),
                at: (a.1 + b.1) / 2.0,
            };
            (runs && within(a.1) && within(b.1)).then_some((side, ends))
        })
        .collect()
}

impl Building {
    /// Finds the plates that go with the wall, and those with an edge at it that stay.
    pub fn plates(&self, m: &mut Moving, ends_at: &[Plan], by: f64, mm: f64, shared: &Shared) {
        let s = m.straight.clone();
        let (a, c) = (s.plan.along, s.plan.across);
        let near = (c.0 - FINISH * mm, c.1 + FINISH * mm);
        // As far as the walls go that it ends at.
        let end = |far: f64, lower: bool| {
            let over = ends_at
                .iter()
                .filter(|e| e.along.0 <= far + TOUCH * mm && e.along.1 >= far - TOUCH * mm);
            over.fold(far, |x, e| {
                if lower {
                    x.min(e.along.0)
                } else {
                    x.max(e.along.1)
                }
            })
        };
        let reach = (end(a.0, true) - FINISH * mm, end(a.1, false) + FINISH * mm);
        for t in self.drawn_things() {
            let kind = self.kind(&t.number);
            if !FLAT.iter().any(|k| kind.starts_with(k)) {
                continue;
            }
            let Ok(prisms) = self.prisms(&t) else {
                continue;
            };
            let mut ends = Vec::new();
            for p in &prisms {
                if meet((p.from, p.to), s.height, -TOUCH * mm) {
                    let found = sides(open(&p.corners), &s, near);
                    ends.extend(found.into_iter().filter(|e| meet(e.0.along, a, TOUCH * mm)));
                }
            }
            if ends.is_empty() {
                continue;
            }
            match self.follows(m, &t, &prisms, &ends, reach, ends_at, by, mm, shared) {
                Ok(Some(b)) => m.plates.push(b),
                Ok(None) => {}
                Err(why) => {
                    m.stay.insert(t.number.clone(), why);
                }
            }
        }
    }

    /// The plate as it goes with the wall, or why it does not; none for one that does not lie
    /// flat.
    #[allow(clippy::too_many_arguments)]
    fn follows(
        &self,
        m: &Moving,
        t: &Record,
        prisms: &[Prism],
        ends: &[(Side, [usize; 2])],
        reach: Span,
        ends_at: &[Plan],
        by: f64,
        mm: f64,
        shared: &Shared,
    ) -> Result<Option<Beside>, String> {
        let s = &m.straight;
        let [prism] = prisms else {
            return Err(format!("it is drawn as {} bodies", prisms.len()));
        };
        let corners = open(&prism.corners);
        let plan = s.plan(corners);
        let long = |x: Span| x.1 - x.0;
        if prism.to - prism.from >= long(plan.along).min(long(plan.across)) {
            return Ok(None);
        }
        if prism.clipped || self.one_body(t).is_err() {
            return Err("a part of it is cut away".into());
        }
        if !s.square_to(corners) {
            return Err("it has a side aslant to the wall".into());
        }
        for (e, _) in ends {
            let over = (reach.0 - e.along.0).max(e.along.1 - reach.1);
            if over > 0.0 {
                return Err(format!(
                    "that edge goes on {} mm past the end of the wall",
                    units_said(over + FINISH * mm, mm)
                ));
            }
        }
        self.belongs(m, t)?;
        self.held(m, t, prism, ends, ends_at, mm, shared)?;
        let mut moved: Vec<usize> = ends.iter().flat_map(|e| e.1).collect();
        moved.sort_unstable();
        moved.dedup();
        let beside = Beside {
            thing: t.clone(),
            prism: Prism {
                corners: corners.to_vec(),
                ..prism.clone()
            },
            corners: moved,
            notches: Vec::new(),
        };
        if !beside.keeps_its_form(s, &beside.moved(s, by), LEAST * mm) {
            return Err("too little of it would be left".into());
        }
        for v in self.relations(&t.number, "Voids", "element") {
            let hole = (self.find(v.said("opening"))).and_then(|o| self.drawn(&o, shared).ok());
            let clear = hole.is_some_and(|all| {
                all.iter().all(|d| {
                    let hole = s.plan(&d.loops[0]);
                    ends.iter().all(|(e, _)| {
                        let strip = (e.at + by.min(0.0), e.at + by.max(0.0));
                        !(meet(hole.along, e.along, -TOUCH * mm)
                            && meet(hole.across, strip, -TOUCH * mm))
                    })
                })
            });
            if !clear {
                return Err(format!(
                    "the hole {} in it is where the edge would go, or is not measured",
                    v.said("opening")
                ));
            }
        }
        Ok(Some(beside))
    }

    /// Whether the file says nothing against it: a plate that is part of a stair stays, and
    /// one of a space that is not beside the wall.
    fn belongs(&self, m: &Moving, t: &Record) -> Result<(), String> {
        for w in self.relations(&t.number, "Aggregates", "parts") {
            let whole = self.kind(w.said("whole"));
            if ["IFCSTAIR", "IFCRAMP"].iter().any(|k| whole.starts_with(k)) {
                return Err("it is a part of a stair or a ramp".into());
            }
        }
        for r in self.referrers(&t.number) {
            let n = self.document.id(r).unwrap_or_default().to_string();
            let kind = self.kind(&n);
            let relation = self.at(r);
            let space = if relation.class == "Boundary" {
                relation.text("space").map(String::from)
            } else if relation.class == "Contained" {
                relation.text("structure").map(String::from)
            } else if kind == "IFCRELCOVERSSPACES" || kind.starts_with("IFCRELSPACEBOUNDARY") {
                let all = arguments(relation.said("content"));
                all.get(4).map(|x| x.to_string())
            } else {
                None
            };
            let Some(space) = space.and_then(|n| self.find(&n)) else {
                continue;
            };
            if space.class == "Space" && !m.rooms.iter().any(|b| b.thing.number == space.number) {
                return Err(format!(
                    "the file says that it belongs to the {}, which is not beside the wall",
                    space.called()
                ));
            }
        }
        Ok(())
    }

    /// Whether nothing that stays ends at the same edge or stands along it: a wall of the storey
    /// above, a room there.
    #[allow(clippy::too_many_arguments)]
    fn held(
        &self,
        m: &Moving,
        t: &Record,
        prism: &Prism,
        ends: &[(Side, [usize; 2])],
        ends_at: &[Plan],
        mm: f64,
        shared: &Shared,
    ) -> Result<(), String> {
        let s = &m.straight;
        // Two walls end to end, which the moved one ends at, are as one there.
        let goes_on = |d: &Drawn, e: &Side| {
            let along = s.plan(&d.loops[0]).along;
            let ends = |before: bool| {
                ends_at.iter().any(|w| {
                    let far = if before {
                        w.across.0 < e.at - LEAST * mm && w.across.1 >= e.at - TOUCH * mm
                    } else {
                        w.across.1 > e.at + LEAST * mm && w.across.0 <= e.at + TOUCH * mm
                    };
                    far && meet(w.along, along, TOUCH * mm)
                })
            };
            !meet(along, s.plan.along, TOUCH * mm) && ends(true) && ends(false)
        };
        for class in ["Wall", "Space"] {
            for other in self.of_class(class).map(|r| self.at(r)) {
                let goes = other.number == m.wall.number
                    || m.ending.iter().any(|w| w.0.number == other.number)
                    || m.rooms.iter().any(|b| b.thing.number == other.number);
                if goes || other.number == t.number {
                    continue;
                }
                let drawn = match self.drawn(&other, shared) {
                    Ok(d) => d,
                    Err(why) => {
                        return Err(format!(
                            "whether the {} is at that edge too cannot be told: {why}",
                            other.called()
                        ));
                    }
                };
                for d in &drawn {
                    if meet(d.height, (prism.from, prism.to), -TOUCH * mm)
                        && ends.iter().any(|(e, _)| {
                            at_the_edge(d, class, s, e, mm) && !(class == "Wall" && goes_on(d, e))
                        })
                    {
                        return Err(format!(
                            "the {} is at that edge too, and stays",
                            other.called()
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Whether an outline has a side at that edge, or is a wall that stands along it.
fn at_the_edge(d: &Drawn, class: &str, s: &Straight, e: &Side, mm: f64) -> bool {
    let close = (e.at - FINISH * mm, e.at + FINISH * mm);
    let shares = |along: Span| meet(along, e.along, TOUCH * mm);
    let plan = s.plan(&d.loops[0]);
    let within = plan.across.0 <= e.at && plan.across.1 >= e.at && shares(plan.along);
    let long = |x: Span| x.1 - x.0;
    match d.exact {
        Exact::Points => within,
        _ if class == "Wall" && within && long(plan.along) > long(plan.across) => true,
        _ => (d.loops.iter())
            .flat_map(|l| sides(open(l), s, close))
            .any(|(side, _)| shares(side.along)),
    }
}

/// The strips at the edges that went with the wall: from where to where along it and
/// across it.
pub fn strips(b: &Beside, s: &Straight, by: f64) -> Vec<(Span, Span)> {
    let (old, n) = (&b.prism.corners, b.prism.corners.len());
    (0..n)
        .map(|i| [i, (i + 1) % n])
        .filter(|ends| ends.iter().all(|i| b.corners.contains(i)))
        .map(|ends| {
            let at = ends.map(|i| (dot(old[i], s.way), dot(old[i], s.across)));
            let across = [at[0].1, at[1].1, at[0].1 + by, at[1].1 + by];
            (span(at.iter().map(|x| x.0)), span(across.into_iter()))
        })
        .filter(|(along, _)| along.1 > along.0)
        .collect()
}
