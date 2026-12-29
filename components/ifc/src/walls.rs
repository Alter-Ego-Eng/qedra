//! A wall moved sideways, with its holes and what fills them; the walls that
//! end at it made longer or shorter, and the outlines of the rooms beside it moved with
//! its faces. Made only where every wall and room it touches is a plain shape at
//! right angles to it: anything else is refused. The floors and ceilings that end at it follow
//! in `plates.rs`, and what else is there is told in `touching.rs`.

use std::collections::{BTreeMap, BTreeSet};

use crate::building::{Building, Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::{Prism, Vector, along, cross, dot, is_body, parallel};
use crate::number::Decimal;
use crate::openings::{Notching, UP};
use crate::reach::Shared;
use crate::units::Units;

/// A room's side this close to a face of the wall goes with it, in
/// millimetres: plaster and the like.
pub const FINISH: f64 = 30.0;
/// Walls this close touch.
pub const TOUCH: f64 = 5.0;
/// What is left of a room or a wall is at least so long.
pub const LEAST: f64 = 100.0;

pub type Span = (f64, f64);

/// A thing in plan, along the wall and across it.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub along: Span,
    pub across: Span,
}

/// A wall as a box in plan: along which way it runs, and from where to where.
#[derive(Debug, Clone)]
pub struct Straight {
    pub way: Vector,
    pub across: Vector,
    pub plan: Plan,
    pub height: Span,
}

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

/// What is asked for: the rooms on both sides, and what else may change.
#[derive(Debug, Clone)]
pub struct Asked {
    pub toward: Record,
    pub away_from: Option<Record>,
    /// All of the wall is meant, with the other rooms it borders.
    pub whole: bool,
    /// The outline of the building may change.
    pub outer: bool,
    /// The wall is a stretch cut from a longer one: the wall in line with it, where it was cut,
    /// stays, and the step between them is left as it is when it is less than the wall is thick.
    pub stretch: bool,
}

/// What a wall takes with it.
#[derive(Debug, Clone)]
pub struct Moving {
    pub wall: Record,
    pub straight: Straight,
    pub rooms: Vec<Beside>,
    /// The walls that end at it, and whether it is at their upper end across.
    pub ending: Vec<(Record, bool)>,
    /// The floors, ceilings and roof plates that end at it.
    pub plates: Vec<Beside>,
    /// Those with an edge at it that stay, and why.
    pub stay: BTreeMap<String, String>,
    /// The rooms that change besides the two named, and whether each becomes smaller.
    pub others: Vec<(Record, bool)>,
    /// Whether the building's outline changes.
    pub outer: bool,
}

/// The walls about one that moves.
#[derive(Debug, Clone, Default)]
struct Around {
    ending: Vec<(Record, bool)>,
    /// Where walls stand along it, those it ends at too.
    stand: Vec<Span>,
    /// The walls it ends at.
    ends_at: Vec<Plan>,
}

pub fn span(values: impl Iterator<Item = f64>) -> Span {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| {
        (s.0.min(v), s.1.max(v))
    })
}

pub fn meet(a: Span, b: Span, by: f64) -> bool {
    a.0.max(b.0) < a.1.min(b.1) - by
}

impl Straight {
    pub fn plan(&self, corners: &[Vector]) -> Plan {
        Plan {
            along: span(corners.iter().map(|c| dot(*c, self.way))),
            across: span(corners.iter().map(|c| dot(*c, self.across))),
        }
    }

    /// Whether every side of an outline runs along the wall or at a right
    /// angle to it.
    pub fn square_to(&self, corners: &[Vector]) -> bool {
        let n = corners.len();
        (0..n).all(|i| {
            let side = along(corners[(i + 1) % n], corners[i], -1.0);
            let (a, b) = (dot(side, self.way).abs(), dot(side, self.across).abs());
            a.min(b) <= a.max(b) * 1e-6
        })
    }
}

/// The corners of an outline without a last one that closes it.
pub fn open(corners: &[Vector]) -> &[Vector] {
    match corners {
        [first, .., last]
            if dot(along(*first, *last, -1.0), along(*first, *last, -1.0)) < 1e-18 =>
        {
            &corners[..corners.len() - 1]
        }
        all => all,
    }
}

pub fn perimeter(corners: &[Vector]) -> f64 {
    let n = corners.len();
    (0..n)
        .map(|i| {
            let d = along(corners[(i + 1) % n], corners[i], -1.0);
            dot(d, d).sqrt()
        })
        .sum()
}

impl Building {
    /// A wall that is one plain box, seen in plan.
    pub fn straight(&self, wall: &Record) -> Done<Straight> {
        let who = wall.called();
        let prisms = self.prisms(wall)?;
        let [prism] = prisms.as_slice() else {
            return refuse(format!("the {who} is drawn as {} bodies", prisms.len()));
        };
        let corners = open(&prism.corners);
        if prism.clipped || corners.len() != 4 {
            return refuse(format!(
                "the {who} is not one plain box: only such a wall is moved"
            ));
        }
        let side = |i: usize| along(corners[i + 1], corners[i], -1.0);
        let (a, b) = (side(0), side(1));
        let long = if dot(a, a) >= dot(b, b) { a } else { b };
        let way = crate::geometry::unit(long)?;
        let mut out = Straight {
            way,
            across: cross(UP, way),
            plan: Plan {
                along: (0.0, 0.0),
                across: (0.0, 0.0),
            },
            height: (prism.from, prism.to),
        };
        if !out.square_to(corners) {
            return refuse(format!(
                "the {who} is not one plain box: only such a wall is moved"
            ));
        }
        out.plan = out.plan(corners);
        Ok(out)
    }

    /// The one extrusion that is the body of a thing, and the representation it is
    /// in.
    pub fn one_body(&self, thing: &Record) -> Done<(String, Record)> {
        let bodies: Vec<Record> = (self.representations(thing)?.into_iter())
            .filter(is_body)
            .collect();
        if let [r] = bodies.as_slice()
            && let [item] = r.list("items").as_slice()
        {
            return Ok((r.number.clone(), self.expect(item, "Extrusion")?));
        }
        refuse(format!("the {} is not drawn as one body", thing.called()))
    }

    /// What goes with a wall that moves by `by` across itself, or why it does not.
    pub fn moving(
        &self,
        wall: &Record,
        asked: &Asked,
        by: f64,
        units: &Units,
        shared: &Shared,
    ) -> Done<(Moving, f64)> {
        let who = wall.called();
        let mm = 0.001 / units.metres;
        let straight = self.straight(wall)?;
        let band = straight.plan.across;
        let near = (band.0 - FINISH * mm, band.1 + FINISH * mm);
        let mut rooms = Vec::new();
        let mut sides = Vec::new();
        let mut sign = None;
        let toward = &asked.toward;
        for r in self.of_class("Space").map(|r| self.at(r)) {
            let named = [Some(toward), asked.away_from.as_ref()];
            let named = named.iter().flatten().any(|n| n.number == r.number);
            let prisms = match self.prisms(&r) {
                Ok(p) => p,
                Err(e) if named => return Err(e),
                // One without a shape has none that would be wrong.
                Err(_) if r.text("shape").is_none() => continue,
                Err(_) if self.is_away(&r, &straight, by.abs(), mm, shared) => continue,
                Err(e) => {
                    return refuse(format!(
                        "whether the {} is beside the {who} cannot be told: {e}",
                        r.called()
                    ));
                }
            };
            for prism in &prisms {
                if !meet((prism.from, prism.to), straight.height, TOUCH * mm) {
                    continue;
                }
                let corners = open(&prism.corners);
                let Some(Side {
                    moved,
                    middle,
                    notches,
                }) = self.sides(&r, corners, &straight, near, mm, asked.stretch)?
                else {
                    continue;
                };
                if prisms.len() > 1 || prism.clipped {
                    return refuse(format!(
                        "the {} beside the {who} is not one plain body",
                        r.called()
                    ));
                }
                let side = (middle - (band.0 + band.1) / 2.0).signum();
                if r.number == toward.number {
                    sign = Some(side);
                }
                sides.push((r.clone(), side));
                rooms.push(Beside {
                    thing: r.clone(),
                    prism: Prism {
                        corners: corners.to_vec(),
                        ..prism.clone()
                    },
                    corners: moved,
                    notches,
                });
            }
        }
        let Some(sign) = sign else {
            return refuse(format!("the {who} is not beside the {}", toward.called()));
        };
        let (ahead, behind): (Vec<_>, Vec<_>) = sides.iter().partition(|s| s.1 == sign);
        let others = separates(wall, asked, &ahead, &behind)?;
        let by = by * sign;
        // No side of a room passes the one across from it.
        for b in &rooms {
            let new = b.moved(&straight, by);
            if !b.keeps_its_form(&straight, &new, LEAST * mm) {
                return refuse(format!(
                    "the {} is too small for the {who} to move so far",
                    b.thing.called()
                ));
            }
        }
        let around = self.around(wall, asked, &straight, by, mm, shared)?;
        let mut bare = 0.0f64;
        for side in [&ahead, &behind] {
            let of = |b: &&Beside| side.iter().any(|s| s.0.number == b.thing.number);
            let mut taken: Vec<Span> = (rooms.iter().filter(of))
                .map(|b| straight.plan(&b.on_the_wall(&straight)).along)
                .chain(around.stand.iter().copied())
                .collect();
            bare = bare.max(gap(straight.plan.along, &mut taken));
        }
        if bare > LEAST * mm && !asked.outer {
            return refuse(format!(
                "{} mm of the {who} border no space of the file: the outside, or a room that the file does not describe. If the building's outline there is meant to change, say \"outerWall\": true",
                units_said(bare, mm)
            ));
        }
        let mut moving = Moving {
            wall: wall.clone(),
            straight,
            rooms,
            ending: around.ending,
            plates: Vec::new(),
            stay: BTreeMap::new(),
            others,
            outer: bare > LEAST * mm,
        };
        self.plates(&mut moving, &around.ends_at, by, mm, shared);
        Ok((moving, by))
    }

    /// Whether a thing drawn by its faces is surely away from the wall, wherever it
    /// goes.
    fn is_away(&self, thing: &Record, s: &Straight, by: f64, mm: f64, shared: &Shared) -> bool {
        let wide = |x: Span| (x.0 - by - FINISH * mm, x.1 + by + FINISH * mm);
        let Ok(all) = self.drawn(thing, shared) else {
            return false;
        };
        all.iter().all(|d| {
            let plan = s.plan(&d.loops[0]);
            !(meet(d.height, s.height, TOUCH * mm)
                && meet(plan.along, wide(s.plan.along), 0.0)
                && meet(plan.across, wide(s.plan.across), 0.0))
        })
    }

    /// The corners of a room on the faces of the wall, and where the room is across
    /// it; none when it is not beside it.
    pub(crate) fn sides(
        &self,
        room: &Record,
        corners: &[Vector],
        s: &Straight,
        near: Span,
        mm: f64,
        notch: bool,
    ) -> Done<Option<Side>> {
        let n = corners.len();
        let (u, v) = (
            |i: usize| dot(corners[i], s.way),
            |i: usize| dot(corners[i], s.across),
        );
        let within = |x: f64| x >= near.0 && x <= near.1;
        let mut moved = BTreeSet::new();
        let mut notches = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let along = span([u(i), u(j)].into_iter());
            if !(within(v(i)) && within(v(j)) && meet(along, s.plan.along, TOUCH * mm)) {
                continue;
            }
            let over = (s.plan.along.0 - along.0).max(along.1 - s.plan.along.1);
            let runs_along = (v(i) - v(j)).abs() < (u(i) - u(j)).abs();
            if over > FINISH * mm && runs_along && notch {
                // Only the part of the side along the wall goes: it gets corners where the
                // wall ends, one that stays and one that goes.
                let a = s.plan.along;
                let mut points = Vec::new();
                if along.0 < a.0 - FINISH * mm {
                    points.extend([(a.0, false), (a.0, true)]);
                }
                if along.1 > a.1 + FINISH * mm {
                    points.extend([(a.1, true), (a.1, false)]);
                }
                if u(i) > u(j) {
                    points.reverse();
                }
                let inside = |x: f64| x >= a.0 - FINISH * mm && x <= a.1 + FINISH * mm;
                moved.extend([i, j].into_iter().filter(|k| inside(u(*k))));
                notches.push(Notch { edge: i, points });
                continue;
            }
            if over > FINISH * mm && runs_along {
                return refuse(format!(
                    "a side of the {} goes {} mm past the end of the wall: something else makes the rest of it",
                    room.called(),
                    units_said(over, mm)
                ));
            }
            moved.extend([i, j]);
        }
        if moved.is_empty() && notches.is_empty() {
            return Ok(None);
        }
        if !s.square_to(corners) {
            return refuse(format!(
                "the {} has a side aslant to the wall",
                room.called()
            ));
        }
        let middle = corners.iter().map(|c| dot(*c, s.across)).sum::<f64>() / n as f64;
        Ok(Some(Side {
            moved: moved.into_iter().collect(),
            middle,
            notches,
        }))
    }

    /// The other walls that end at a wall that moves; refused when one would
    /// be left behind, or run into.
    fn around(
        &self,
        wall: &Record,
        asked: &Asked,
        s: &Straight,
        by: f64,
        mm: f64,
        shared: &Shared,
    ) -> Done<Around> {
        let who = wall.called();
        let t = TOUCH * mm;
        let (a, c) = (s.plan.along, s.plan.across);
        let swept = (c.0 + by.min(0.0), c.1 + by.max(0.0));
        let mut out = Around::default();
        let reach = |x: Span| (x.0 - t, x.1 + t);
        let mut ends: [Vec<(Span, String)>; 2] = Default::default();
        for w in self.of_class("Wall").map(|r| self.at(r)) {
            if w.number == wall.number {
                continue;
            }
            let prisms = match self.prisms(&w) {
                Ok(p) => p,
                Err(_) if w.text("shape").is_none() => continue,
                Err(_) if self.is_away(&w, s, by.abs(), mm, shared) => continue,
                Err(e) => {
                    return refuse(format!(
                        "whether the {} meets the {who} cannot be told: {e}",
                        w.called()
                    ));
                }
            };
            for prism in &prisms {
                if !meet((prism.from, prism.to), s.height, t) {
                    continue;
                }
                let corners = open(&prism.corners);
                let plan = s.plan(corners);
                let touches = meet(plan.along, reach(a), 0.0) && meet(plan.across, reach(c), 0.0);
                let in_the_way =
                    meet(plan.along, reach(a), 0.0) && meet(plan.across, reach(swept), 0.0);
                if !in_the_way {
                    continue;
                }
                // The wall in line with a stretch that was cut from it stays where it is.
                let in_line = (plan.across.0 - c.0).abs() <= t && (plan.across.1 - c.1).abs() <= t;
                if asked.stretch && in_line && (plan.along.1 <= a.0 + t || plan.along.0 >= a.1 - t)
                {
                    if by.abs() > (c.1 - c.0) - LEAST * mm {
                        return refuse(format!(
                            "the {who} would move farther than it is thick from the {} in line with it: a piece across would be needed there, and none is made",
                            w.called()
                        ));
                    }
                    continue;
                }
                if corners.len() != 4 || !s.square_to(corners) {
                    return refuse(format!(
                        "the {} meets the {who} and is no box at a right angle to it",
                        w.called()
                    ));
                }
                let covers_an_end = plan.along.0 < a.0 - t || plan.along.1 > a.1 + t;
                let past = (plan.across.0 < c.0 - t, plan.across.1 > c.1 + t);
                if covers_an_end {
                    // The wall ends at this one, and has to end at it still.
                    let goes_on = plan.across.0 <= swept.0 + t && plan.across.1 >= swept.1 - t;
                    if !goes_on && meet(plan.along, a, t) {
                        return refuse(format!("the {who} would run into the {}", w.called()));
                    }
                    // Another may go on where this one ends.
                    let lower = plan.along.0 < a.0 - t;
                    ends[usize::from(lower)].push((plan.across, w.called()));
                    if meet(plan.across, reach(c), 0.0) {
                        self.ends_beside_holes(wall, &w, s, by, mm)?;
                        out.stand.push(plan.along);
                        out.ends_at.push(plan);
                    }
                    continue;
                }
                out.stand.push(plan.along);
                match past {
                    // It crosses the wall, before and after.
                    (true, true)
                        if plan.across.0 <= swept.0 - t && plan.across.1 >= swept.1 + t => {}
                    _ if !touches => {
                        return refuse(format!("the {who} would run into the {}", w.called()));
                    }
                    (true, false) | (false, true) if prisms.len() == 1 && !prism.clipped => {
                        let upper = past.0;
                        let size = plan.across.1 - plan.across.0;
                        if size + if upper { by } else { -by } < LEAST * mm {
                            return refuse(format!("nothing would be left of the {}", w.called()));
                        }
                        self.holes_stay(&w, s, if upper { by } else { -by }, upper, mm)?;
                        out.ending.push((w.clone(), upper));
                    }
                    _ => {
                        return refuse(format!(
                            "the {} stands along the {who}, or is not one plain box",
                            w.called()
                        ));
                    }
                }
            }
        }
        // It has to end at them still.
        for at in &ends {
            let mut spans: Vec<Span> = at.iter().map(|e| e.0).collect();
            let Some((_, name)) = at.iter().find(|e| meet(e.0, reach(c), 0.0)).or(at.first())
            else {
                continue;
            };
            if gap((swept.0 + t, swept.1 - t), &mut spans) > t {
                return refuse(format!(
                    "the {who} ends at the {name}, and would no longer: it is too short there"
                ));
            }
        }
        Ok(out)
    }

    /// Whether a wall that moves along another, which it ends at, ends in none of its holes
    /// that it did not end in before.
    fn ends_beside_holes(
        &self,
        wall: &Record,
        other: &Record,
        s: &Straight,
        by: f64,
        mm: f64,
    ) -> Done<()> {
        let t = TOUCH * mm;
        let (a, c) = (s.plan.along, s.plan.across);
        for v in self.relations(&other.number, "Voids", "element") {
            let opening = self.expect(v.said("opening"), "Opening")?;
            let Ok(prisms) = self.prisms(&opening) else {
                // Told by `touching.rs`, where it is near.
                continue;
            };
            for p in &prisms {
                let plan = s.plan(open(&p.corners));
                let reached =
                    meet((p.from, p.to), s.height, t) && meet(plan.along, (a.0 - t, a.1 + t), 0.0);
                let at = |band: Span| meet(plan.across, band, t);
                if reached && at((c.0 + by, c.1 + by)) && !at(c) {
                    let fill = self.relations(&opening.number, "Fills", "opening");
                    let what = match fill.first().and_then(|f| self.find(f.said("element"))) {
                        Some(f) => f.called(),
                        None => opening.called(),
                    };
                    return refuse(format!(
                        "the {} would end in the hole of the {what}, in the {}",
                        wall.called(),
                        other.called()
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the holes of a wall that becomes shorter stay inside it.
    fn holes_stay(
        &self,
        wall: &Record,
        s: &Straight,
        longer: f64,
        upper: bool,
        mm: f64,
    ) -> Done<()> {
        if longer >= 0.0 {
            return Ok(());
        }
        let plan = s.plan(open(&self.prisms(wall)?[0].corners)).across;
        for v in self.relations(&wall.number, "Voids", "element") {
            let opening = self.expect(v.said("opening"), "Opening")?;
            let extents = self.prisms(&opening).map(|all| {
                span(
                    all.iter()
                        .flat_map(|p| &p.corners)
                        .map(|c| dot(*c, s.across)),
                )
            });
            let stays = match extents {
                Ok(x) if upper => x.1 <= plan.1 + longer - TOUCH * mm,
                Ok(x) => x.0 >= plan.0 - longer + TOUCH * mm,
                Err(_) => false,
            };
            if !stays {
                return refuse(format!(
                    "the {} would be shorter than the place of its hole {}",
                    wall.called(),
                    opening.number
                ));
            }
        }
        Ok(())
    }

    /// The things that stand in the placement `number` or in one within it; none
    /// when there is another than `mine`.
    fn only_of(&self, number: &str, mine: &BTreeSet<String>) -> bool {
        let mut todo = vec![number.to_string()];
        let mut seen = 0;
        while let Some(p) = todo.pop() {
            seen += 1;
            for r in self.referrers(&p) {
                let n = self.document.id(r).unwrap_or_default().to_string();
                match self.document.class(r) {
                    "Placement" => todo.push(n),
                    _ if mine.contains(&n) => {}
                    _ => return false,
                }
            }
            if seen > 1000 {
                return false;
            }
        }
        true
    }
}

pub fn units_said(x: f64, mm: f64) -> String {
    format!("{:.0}", x / mm)
}

/// The longest part of `all` that none of `taken` covers.
fn gap(all: Span, taken: &mut [Span]) -> f64 {
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut at, mut most) = (all.0, 0.0f64);
    for t in taken.iter() {
        most = most.max(t.0.min(all.1) - at);
        at = at.max(t.1);
    }
    most.max(all.1 - at)
}

/// Whether a wall stands between the two rooms meant, and no others that would change
/// unasked: those that change too, and whether each becomes smaller.
fn separates(
    wall: &Record,
    asked: &Asked,
    ahead: &[&(Record, f64)],
    behind: &[&(Record, f64)],
) -> Done<Vec<(Record, bool)>> {
    let (who, toward) = (wall.called(), asked.toward.called());
    if let Some(from) = &asked.away_from
        && !behind.iter().any(|s| s.0.number == from.number)
    {
        return refuse(format!(
            "the {who} is not between the {toward} and the {}",
            from.called()
        ));
    }
    if behind.is_empty() && !asked.outer {
        return refuse(format!(
            "the {who} is beside the {toward} and has no space of the file on its other side: it is an outer wall, or the room there is not described. If the building's outline is meant to change with it, say \"outerWall\": true"
        ));
    }
    let from = match (&asked.away_from, behind) {
        (Some(from), _) => Some(from.number.as_str()),
        (None, [one]) => Some(one.0.number.as_str()),
        _ => None,
    };
    let rest = |all: &[&(Record, f64)], but: Option<&str>, smaller: bool| -> Vec<(Record, bool)> {
        (all.iter())
            .filter(|s| Some(s.0.number.as_str()) != but)
            .map(|s| (s.0.clone(), smaller))
            .collect()
    };
    let mut others = rest(ahead, Some(&asked.toward.number), true);
    others.extend(rest(behind, from, false));
    if !others.is_empty() && !asked.whole {
        let names: Vec<String> = (others.iter())
            .map(|o| format!("the {}", o.0.called()))
            .collect();
        let name_it = match (from, behind.len()) {
            (None, 2..) => {
                ", or name the one it moves away from (\"awayFrom\") to be told which are left"
            }
            _ => "",
        };
        return refuse(format!(
            "the {who} goes on past the two rooms: {} would change too. A part of a wall is not moved: if all of it is meant, say \"wholeWall\": true{name_it}",
            names.join(", ")
        ));
    }
    Ok(others)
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

impl Draft<'_> {
    /// Moves the wall by `by` across itself, with all that goes with it.
    pub fn move_wall(&mut self, m: &Moving, by: Decimal, units: &Units) -> Done<()> {
        let b = self.building;
        let across = m.straight.across;

        // The wall, its holes and what is in them.
        let mut things = vec![m.wall.clone()];
        for v in b.relations(&m.wall.number, "Voids", "element") {
            let opening = b.get(v.said("opening"))?;
            for f in b.relations(&opening.number, "Fills", "opening") {
                things.push(b.get(f.said("element"))?);
            }
            things.push(opening);
        }
        let mine: BTreeSet<String> = things.iter().map(|t| t.number.clone()).collect();
        let mut done: BTreeSet<String> = BTreeSet::new();
        for t in &things {
            let Some(own) = t.text("placement") else {
                return refuse(format!("{} has no placement that is read here", t.number));
            };
            // The outermost placement in which nothing else stands.
            let (mut chosen, mut next) = (None, Some(own.to_string()));
            while let Some(p) = next.take() {
                if !b.only_of(&p, &mine) {
                    break;
                }
                next = b.expect(&p, "Placement")?.text("parent").map(String::from);
                chosen = Some(p);
            }
            let place = match chosen {
                Some(p) => p,
                None => {
                    // One for each thing: IFC2X3 lets a placement place one.
                    let copy = self.copy(own)?;
                    self.set(&t.number, "placement", copy.clone().into());
                    copy
                }
            };
            if done.insert(place.clone()) {
                let parent = self.get(&place)?.text("parent").map(String::from);
                let frame = b.placement(parent.as_deref())?;
                self.shift_axes(&place, &frame.local(across), by)?;
            }
        }

        // The walls that end at it.
        for (w, upper) in &m.ending {
            let (r, item) = b.one_body(w)?;
            let frame = b.placement(w.text("placement"))?;
            let body = b.body(&item.number, frame)?;
            let Some((k, s)) =
                (0..3).find_map(|k| Some((k, parallel(body.solid.axes[k], across)?)))
            else {
                return refuse(format!(
                    "the {} is not at a right angle to the wall",
                    w.called()
                ));
            };
            let zero = Decimal::ZERO;
            let ends = match (*upper, s > 0.0) {
                (true, true) => (zero, by),
                (true, false) => (by.negative(), zero),
                (false, true) => (by, zero),
                (false, false) => (zero, by.negative()),
            };
            self.reshape(w, &r, &body, k, ends)?;
            self.left_as_drawn(w)?;
            self.made_before(w, &m.straight, units)?;
        }

        // The rooms, and the floors and ceilings that end at the wall.
        for beside in m.rooms.iter().chain(&m.plates) {
            self.move_sides(beside, &m.straight, by)?;
            self.left_as_drawn(&beside.thing)?;
            self.outline_quantities(beside, &m.straight, by, units)?;
        }
        for (room, smaller) in &m.others {
            self.uncertain(
                &room.number,
                format!(
                    "the wall borders it too, and it became {} with it",
                    if *smaller { "smaller" } else { "larger" }
                ),
            );
        }
        if m.outer {
            self.outline_changed(&m.wall)?;
        }
        self.told(&m.wall)?;
        for t in &things {
            if t.class != "Wall" {
                self.told(t)?;
            }
        }
        Ok(())
    }

    /// The drawings of a thing beside its body, which keep its old outline.
    fn left_as_drawn(&mut self, thing: &Record) -> Done<()> {
        for r in self.building.representations(thing)? {
            if !is_body(&r) {
                self.uncertain(
                    &r.number,
                    format!(
                        "'{}' of the {} is drawn as it was",
                        r.said("identifier"),
                        thing.called()
                    ),
                );
            }
        }
        Ok(())
    }

    /// Moves the corners of a room's outline that are on the wall.
    fn move_sides(&mut self, beside: &Beside, s: &Straight, by: Decimal) -> Done<()> {
        let b = self.building;
        let (r, item) = b.one_body(&beside.thing)?;
        let frame = b.placement(beside.thing.text("placement"))?;
        let stands = b.stands(&item, frame)?;
        let profile = b.get(item.said("profile"))?;
        if parallel(stands.axes[2], UP).is_none() {
            return refuse(format!(
                "the {} is not drawn upright",
                beside.thing.called()
            ));
        }
        if !beside.notches.is_empty() && profile.class == "Rectangle" {
            return refuse(format!(
                "the {} is drawn as a rectangle that would need corners to be moved along a part of the wall: not done",
                beside.thing.called()
            ));
        }
        if profile.class == "Rectangle" {
            let body = b.body(&item.number, frame)?;
            let Some((k, way)) =
                (0..2).find_map(|k| Some((k, parallel(body.solid.axes[k], s.across)?)))
            else {
                return refuse(format!(
                    "the {} is not at a right angle to the wall",
                    beside.thing.called()
                ));
            };
            let middle = dot(body.solid.middle(), s.across);
            let at = dot(beside.prism.corners[beside.corners[0]], s.across);
            let zero = Decimal::ZERO;
            let ends = match (at > middle, way > 0.0) {
                // All of it goes, both ends alike.
                _ if beside.corners.len() == beside.prism.corners.len() => {
                    let by = if way > 0.0 { by } else { by.negative() };
                    (by, by)
                }
                (true, true) => (zero, by),
                (true, false) => (by.negative(), zero),
                (false, true) => (by, zero),
                (false, false) => (zero, by.negative()),
            };
            return self.reshape(&beside.thing, &r, &body, k, ends);
        }
        let local = stands.local(s.across);
        let along = stands.local(s.way);
        let notching = Notching {
            moved: &beside.corners,
            notches: &beside.notches,
            world: &beside.prism.corners,
            along: s.way,
            plane_along: &[along[0], along[1]],
        };
        self.shift_corners(
            &beside.thing,
            &r,
            &item,
            &notching,
            &[local[0], local[1]],
            by,
        )
    }
}

impl Moving {
    /// Whether the file edited has the wall, its rooms and the walls that end at
    /// it where they were asked to be.
    pub fn came_out(&self, after: &Building, by: f64, units: &Units) -> Done<bool> {
        let near =
            |a: f64, b: f64| units.mm((a - b).abs()) <= 1e-3 || (a - b).abs() <= a.abs() * 1e-12;
        let wall = after.straight(&after.get(&self.wall.number)?)?;
        let c = self.straight.plan.across;
        let now = wall.plan(&wall.corners());
        let old = self.straight.plan(&self.straight.corners());
        // The same way of looking, whichever way the wall is found to run.
        let turn = dot(wall.across, self.straight.across);
        let across = if turn > 0.0 {
            now.across
        } else {
            (-now.across.1, -now.across.0)
        };
        let mut right = near(across.0, c.0 + by) && near(across.1, c.1 + by);
        right &= near(now.along.1 - now.along.0, old.along.1 - old.along.0);
        for beside in self.rooms.iter().chain(&self.plates) {
            let room = after.prisms(&after.thing(&beside.thing.number)?)?;
            let asked = beside.moved(&self.straight, by);
            let corners = open(&room[0].corners);
            right &= corners.len() == asked.len()
                && asked
                    .iter()
                    .all(|a| corners.iter().any(|c| (0..3).all(|i| near(a[i], c[i]))));
        }
        for (w, upper) in &self.ending {
            let of = |b: &Building| -> Done<Span> {
                Ok(self
                    .straight
                    .plan(open(&b.prisms(&b.get(&w.number)?)?[0].corners))
                    .across)
            };
            let is = of(after)?;
            // Its other end stays, and this one is within the wall again.
            let end = if *upper { is.1 } else { is.0 };
            right &= end >= c.0 + by - units_touch(units) && end <= c.1 + by + units_touch(units);
        }
        Ok(right)
    }
}

pub fn units_touch(units: &Units) -> f64 {
    2.0 * TOUCH * 0.001 / units.metres
}

impl Straight {
    fn corners(&self) -> Vec<Vector> {
        let at = |u: f64, v: f64| along(along([0.0; 3], self.way, u), self.across, v);
        let (a, c) = (self.plan.along, self.plan.across);
        vec![at(a.0, c.0), at(a.1, c.0), at(a.1, c.1), at(a.0, c.1)]
    }

    /// How long the wall is, and how thick.
    pub fn size(&self) -> (f64, f64) {
        (
            self.plan.along.1 - self.plan.along.0,
            self.plan.across.1 - self.plan.across.0,
        )
    }
}
