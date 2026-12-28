//! A wall moved sideways, with its holes and what fills them; the walls that
//! end at it made longer or shorter, and the outlines of the rooms beside it moved with
//! its faces. Made only where every wall and room it touches is a plain shape at
//! right angles to it: anything else is refused.

use std::collections::BTreeSet;

use crate::building::{Building, Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::{Prism, Vector, along, area, cross, dot, is_body, parallel};
use crate::number::Decimal;
use crate::openings::UP;
use crate::units::Units;

/// A room's side this close to a face of the wall goes with it, in
/// millimetres: plaster and the like.
const FINISH: f64 = 30.0;
/// Walls this close touch.
const TOUCH: f64 = 5.0;
/// What is left of a room or a wall is at least so long.
const LEAST: f64 = 100.0;

type Span = (f64, f64);

/// A thing in plan, along the wall and across it.
#[derive(Debug, Clone, Copy)]
struct Plan {
    along: Span,
    across: Span,
}

/// A wall as a box in plan: along which way it runs, and from where to where.
#[derive(Debug, Clone)]
pub struct Straight {
    pub way: Vector,
    pub across: Vector,
    plan: Plan,
    height: Span,
}

/// A room beside the wall: which corners of its outline go with the wall.
#[derive(Debug, Clone)]
struct Beside {
    room: Record,
    prism: Prism,
    corners: Vec<usize>,
}

/// What a wall takes with it.
#[derive(Debug, Clone)]
pub struct Moving {
    wall: Record,
    straight: Straight,
    rooms: Vec<Beside>,
    /// The walls that end at it, and whether it is at their upper end across.
    ending: Vec<(Record, bool)>,
}

fn span(values: impl Iterator<Item = f64>) -> Span {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| {
        (s.0.min(v), s.1.max(v))
    })
}

fn meet(a: Span, b: Span, by: f64) -> bool {
    a.0.max(b.0) < a.1.min(b.1) - by
}

impl Straight {
    fn plan(&self, corners: &[Vector]) -> Plan {
        Plan {
            along: span(corners.iter().map(|c| dot(*c, self.way))),
            across: span(corners.iter().map(|c| dot(*c, self.across))),
        }
    }

    /// Whether every side of an outline runs along the wall or at a right
    /// angle to it.
    fn square_to(&self, corners: &[Vector]) -> bool {
        let n = corners.len();
        (0..n).all(|i| {
            let side = along(corners[(i + 1) % n], corners[i], -1.0);
            let (a, b) = (dot(side, self.way).abs(), dot(side, self.across).abs());
            a.min(b) <= a.max(b) * 1e-6
        })
    }
}

/// The corners of an outline without a last one that closes it.
fn open(corners: &[Vector]) -> &[Vector] {
    match corners {
        [first, .., last]
            if dot(along(*first, *last, -1.0), along(*first, *last, -1.0)) < 1e-18 =>
        {
            &corners[..corners.len() - 1]
        }
        all => all,
    }
}

fn perimeter(corners: &[Vector]) -> f64 {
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
    fn one_body(&self, thing: &Record) -> Done<(String, Record)> {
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
        toward: &Record,
        by: f64,
        units: &Units,
    ) -> Done<(Moving, f64)> {
        let who = wall.called();
        let mm = 0.001 / units.metres;
        let straight = self.straight(wall)?;
        let band = straight.plan.across;
        let near = (band.0 - FINISH * mm, band.1 + FINISH * mm);
        let mut rooms = Vec::new();
        let mut sign = None;
        for r in self.of_class("Space").map(|r| self.at(r)) {
            let asked = r.number == toward.number;
            let prisms = match self.prisms(&r) {
                Ok(p) => p,
                Err(e) if asked => return Err(e),
                // One without a shape has none that would be wrong.
                Err(_) if r.text("shape").is_none() => continue,
                Err(_) if self.is_away(&r, &straight, by.abs(), mm) => continue,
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
                let Some((moved, middle)) = self.sides(&r, corners, &straight, near, mm)? else {
                    continue;
                };
                if prisms.len() > 1 || prism.clipped {
                    return refuse(format!(
                        "the {} beside the {who} is not one plain body",
                        r.called()
                    ));
                }
                if asked {
                    let side = middle - (band.0 + band.1) / 2.0;
                    sign = Some(side.signum());
                }
                rooms.push(Beside {
                    room: r.clone(),
                    prism: Prism {
                        corners: corners.to_vec(),
                        ..prism.clone()
                    },
                    corners: moved,
                });
            }
        }
        let Some(sign) = sign else {
            return refuse(format!("the {who} is not beside the {}", toward.called()));
        };
        let by = by * sign;
        // No side of a room passes the one across from it.
        for b in &rooms {
            let new = b.moved(&straight, by);
            if !b.keeps_its_form(&new, LEAST * mm) {
                return refuse(format!(
                    "the {} is too small for the {who} to move so far",
                    b.room.called()
                ));
            }
        }
        let ending = self.ending(wall, &straight, by, mm)?;
        Ok((
            Moving {
                wall: wall.clone(),
                straight,
                rooms,
                ending,
            },
            by,
        ))
    }

    /// Whether a thing drawn by its faces is surely away from the wall, wherever it
    /// goes.
    fn is_away(&self, thing: &Record, s: &Straight, by: f64, mm: f64) -> bool {
        let Some(points) = self.points_of(thing) else {
            return false;
        };
        let plan = s.plan(&points);
        let height = span(points.iter().map(|p| p[2]));
        let wide = |x: Span| (x.0 - by - FINISH * mm, x.1 + by + FINISH * mm);
        !(meet(height, s.height, TOUCH * mm)
            && meet(plan.along, wide(s.plan.along), 0.0)
            && meet(plan.across, wide(s.plan.across), 0.0))
    }

    /// The corners of a room on the faces of the wall, and where the room is across
    /// it; none when it is not beside it.
    fn sides(
        &self,
        room: &Record,
        corners: &[Vector],
        s: &Straight,
        near: Span,
        mm: f64,
    ) -> Done<Option<(Vec<usize>, f64)>> {
        let n = corners.len();
        let (u, v) = (
            |i: usize| dot(corners[i], s.way),
            |i: usize| dot(corners[i], s.across),
        );
        let within = |x: f64| x >= near.0 && x <= near.1;
        let mut moved = BTreeSet::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let along = span([u(i), u(j)].into_iter());
            if !(within(v(i)) && within(v(j)) && meet(along, s.plan.along, TOUCH * mm)) {
                continue;
            }
            let over = (s.plan.along.0 - along.0).max(along.1 - s.plan.along.1);
            if over > FINISH * mm && (v(i) - v(j)).abs() < (u(i) - u(j)).abs() {
                return refuse(format!(
                    "a side of the {} goes {} mm past the end of the wall: something else makes the rest of it",
                    room.called(),
                    units_said(over, mm)
                ));
            }
            moved.extend([i, j]);
        }
        if moved.is_empty() {
            return Ok(None);
        }
        if !s.square_to(corners) {
            return refuse(format!(
                "the {} has a side aslant to the wall",
                room.called()
            ));
        }
        let middle = corners.iter().map(|c| dot(*c, s.across)).sum::<f64>() / n as f64;
        Ok(Some((moved.into_iter().collect(), middle)))
    }

    /// The other walls that end at a wall that moves; refused when one would
    /// be left behind, or run into.
    fn ending(&self, wall: &Record, s: &Straight, by: f64, mm: f64) -> Done<Vec<(Record, bool)>> {
        let who = wall.called();
        let t = TOUCH * mm;
        let (a, c) = (s.plan.along, s.plan.across);
        let swept = (c.0 + by.min(0.0), c.1 + by.max(0.0));
        let mut out = Vec::new();
        for w in self.of_class("Wall").map(|r| self.at(r)) {
            if w.number == wall.number {
                continue;
            }
            let prisms = match self.prisms(&w) {
                Ok(p) => p,
                Err(_) if w.text("shape").is_none() => continue,
                Err(_) if self.is_away(&w, s, by.abs(), mm) => continue,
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
                let reach = |x: Span| (x.0 - t, x.1 + t);
                let touches = meet(plan.along, reach(a), 0.0) && meet(plan.across, reach(c), 0.0);
                let in_the_way =
                    meet(plan.along, reach(a), 0.0) && meet(plan.across, reach(swept), 0.0);
                if !in_the_way {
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
                    if plan.across.0 <= swept.0 + t && plan.across.1 >= swept.1 - t {
                        continue;
                    }
                    return refuse(format!(
                        "the {who} ends at the {}, and would no longer: it is too short there",
                        w.called()
                    ));
                }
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
                        out.push((w.clone(), upper));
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
        Ok(out)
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

fn units_said(x: f64, mm: f64) -> String {
    format!("{:.0}", x / mm)
}

impl Beside {
    /// The outline with the wall moved by `by`.
    fn moved(&self, s: &Straight, by: f64) -> Vec<Vector> {
        let mut new = self.prism.corners.clone();
        for i in &self.corners {
            new[*i] = along(new[*i], s.across, by);
        }
        new
    }

    /// Whether every side still goes the way it went, and is long enough.
    fn keeps_its_form(&self, new: &[Vector], least: f64) -> bool {
        let old = &self.prism.corners;
        let n = old.len();
        (0..n).all(|i| {
            let side = |c: &[Vector]| along(c[(i + 1) % n], c[i], -1.0);
            let (a, b) = (side(old), side(new));
            let (was, is) = (dot(a, a).sqrt(), dot(b, b).sqrt());
            let turned = dot(a, b) <= 0.0;
            !turned && ((was - is).abs() < 1e-9 * was.max(1.0) || is >= least)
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
            self.made_before(w)?;
        }

        // The rooms.
        for beside in &m.rooms {
            self.move_sides(beside, &m.straight, by)?;
            self.left_as_drawn(&beside.room)?;
            self.room_quantities(beside, &m.straight, by, units)?;
            self.uncertain(
                &beside.room.number,
                "whether something stands in it where the wall is now, or was fixed to the wall, was not looked at",
            );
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

    /// The quantities of a wall made longer or shorter.
    fn made_before(&mut self, wall: &Record) -> Done<()> {
        let b = self.building;
        for d in b.relations(&wall.number, "Defines", "objects") {
            let set = b.get(d.said("definition"))?;
            if set.class == "QuantitySet" {
                self.uncertain(
                    &set.number,
                    format!(
                        "the quantities {} of the {} are those of its old length",
                        set.said("name"),
                        wall.called()
                    ),
                );
            }
        }
        self.told(wall)
    }

    /// Moves the corners of a room's outline that are on the wall.
    fn move_sides(&mut self, beside: &Beside, s: &Straight, by: Decimal) -> Done<()> {
        let b = self.building;
        let (r, item) = b.one_body(&beside.room)?;
        let frame = b.placement(beside.room.text("placement"))?;
        let stands = b.stands(&item, frame)?;
        let profile = b.get(item.said("profile"))?;
        if parallel(stands.axes[2], UP).is_none() {
            return refuse(format!("the {} is not drawn upright", beside.room.called()));
        }
        if profile.class == "Rectangle" {
            let body = b.body(&item.number, frame)?;
            let Some((k, way)) =
                (0..2).find_map(|k| Some((k, parallel(body.solid.axes[k], s.across)?)))
            else {
                return refuse(format!(
                    "the {} is not at a right angle to the wall",
                    beside.room.called()
                ));
            };
            let middle = dot(body.solid.middle(), s.across);
            let at = dot(beside.prism.corners[beside.corners[0]], s.across);
            let zero = Decimal::ZERO;
            let ends = match (at > middle, way > 0.0) {
                (true, true) => (zero, by),
                (true, false) => (by.negative(), zero),
                (false, true) => (by, zero),
                (false, false) => (zero, by.negative()),
            };
            return self.reshape(&beside.room, &r, &body, k, ends);
        }
        let local = stands.local(s.across);
        self.shift_corners(
            &beside.room,
            &r,
            &item,
            &beside.corners,
            &[local[0], local[1]],
            by,
        )
    }

    /// The area, the way round and the volume of a room, where the old ones are
    /// what its old outline gives.
    fn room_quantities(
        &mut self,
        beside: &Beside,
        s: &Straight,
        by: Decimal,
        units: &Units,
    ) -> Done<()> {
        let b = self.building;
        let (old, new) = (&beside.prism.corners, beside.moved(s, by.value()));
        let height = beside.prism.to - beside.prism.from;
        for d in b.relations(&beside.room.number, "Defines", "objects") {
            let set = b.get(d.said("definition"))?;
            let shared = d.list("objects").len() > 1
                || b.relations(&set.number, "Defines", "definition").len() > 1;
            for q in set.list("quantities").iter().filter_map(|n| b.find(n)) {
                let name = q.said("name");
                let sizes = if name.ends_with("FloorArea")
                    || name.ends_with("CeilingArea")
                    || name == "Area"
                {
                    (area(old), area(&new))
                } else if name.ends_with("Perimeter") {
                    (perimeter(old), perimeter(&new))
                } else if name.ends_with("Volume") {
                    (area(old) * height, area(&new) * height)
                } else if q.said("keyword") == "IFCQUANTITYLENGTH" {
                    continue;
                } else {
                    self.uncertain(
                        &q.number,
                        format!(
                            "the quantity {}.{name} is that of the old outline",
                            set.said("name")
                        ),
                    );
                    continue;
                };
                self.quantity(&set, &q, shared, sizes, None, units)?;
            }
        }
        self.told(&beside.room)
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
        for beside in &self.rooms {
            let room = after.prisms(&after.get(&beside.room.number)?)?;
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

fn units_touch(units: &Units) -> f64 {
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
