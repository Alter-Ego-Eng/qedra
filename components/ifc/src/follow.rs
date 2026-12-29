//! What depends on a size, in words or in numbers: quantities computed again where
//! the old ones follow from the old size, and all else told.

use qed_model::grammar::step_text;

use crate::building::{Building, Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::{area, cross, dot};
use crate::number::Decimal;
use crate::openings::{Hole, Move, UP, length, more, overlap, stretches, sum};
use crate::reach::arguments;
use crate::units::Units;
use crate::walls::{Beside, Straight, open, perimeter, span};

/// How the kinds of boundaries of spaces begin: later versions have three.
const BOUNDARY: &str = "IFCRELSPACEBOUNDARY";

impl Building {
    /// The boundaries of a space, or between a space and a thing, that are drawn.
    fn boundaries(&self, number: &str) -> Vec<String> {
        let drawn = |r: &Record| match r.class.as_str() {
            "Boundary" => r.text("geometry").is_some(),
            _ => {
                let all = arguments(r.said("content"));
                all.get(6).is_some_and(|x| x.starts_with('#'))
            }
        };
        (self.referrers(number).into_iter())
            .map(|r| self.at(r))
            .filter(|r| self.kind(&r.number).starts_with(BOUNDARY))
            .filter(drawn)
            .map(|r| r.number)
            .collect()
    }
}

impl Draft<'_> {
    /// What else says the size of the hole, or was made from it: quantities are
    /// computed again where the old ones are what the old sizes give; the rest is
    /// told.
    pub fn follow(
        &mut self,
        hole: &Hole,
        by: Move,
        before: [f64; 3],
        after: [f64; 3],
        units: &Units,
    ) -> Done<()> {
        let b = self.building;
        let longer = by.difference()?;
        let changed = usize::from(by.upwards);
        for thing in [&hole.element, &hole.opening] {
            for d in b.relations(&thing.number, "Defines", "objects") {
                let set = b.get(d.said("definition"))?;
                let shared = d.list("objects").len() > 1
                    || b.relations(&set.number, "Defines", "definition").len() > 1;
                for q in set.list("quantities").iter().filter_map(|n| b.find(n)) {
                    let area = |s: [f64; 3]| s[0] * s[1];
                    let (from, to, exact) = match (q.said("name"), changed) {
                        ("Width", 0) | ("Height", 1) => {
                            (before[changed], after[changed], Some(longer))
                        }
                        ("Area", _) => (area(before), area(after), None),
                        ("Perimeter", _) => (
                            2.0 * (before[0] + before[1]),
                            2.0 * (after[0] + after[1]),
                            sum(longer, longer).ok(),
                        ),
                        ("Volume", _) => (area(before) * before[2], area(after) * after[2], None),
                        _ => continue,
                    };
                    self.quantity(&set, &q, shared, (from, to), exact, units)?;
                }
            }
            let sizes = [
                (before[changed], 1),
                (before[0] * before[1], 2),
                (before[0] * before[1] * before[2], 3),
            ];
            self.properties_of_before(thing, &sizes, units)?;
            self.told(thing)?;
        }
        for t in b.relations(&hole.element.number, "Typed", "objects") {
            self.uncertain(
                t.said("type"),
                format!(
                    "the type of the {}, shared by {}: a size in its name or its properties is that of before",
                    hole.element.called(),
                    t.list("objects").len()
                ),
            );
        }
        let Some(wall) = &hole.wall else {
            return Ok(());
        };
        for bound in b.boundaries(&wall.number) {
            self.boundary(
                &bound,
                "a boundary between a space and the wall, drawn when the hole had its old size"
                    .into(),
            );
        }
        self.wall_quantities(hole, wall, before, after, units)
    }

    /// A boundary is told once, though it is one of a space and of a wall.
    fn boundary(&mut self, number: &str, why: String) {
        if !self.uncertain.iter().any(|u| u.number == number) {
            self.uncertain(number, why);
        }
    }

    /// The properties of a thing that say one of its old sizes: each with its power, a
    /// length, an area or a volume.
    pub fn properties_of_before(
        &mut self,
        thing: &Record,
        sizes: &[(f64, i32)],
        units: &Units,
    ) -> Done<()> {
        let b = self.building;
        for d in b.relations(&thing.number, "Defines", "objects") {
            let set = b.get(d.said("definition"))?;
            for p in set.list("properties").iter().filter_map(|n| b.find(n)) {
                let Some(value) = p.fields.get("value") else {
                    continue;
                };
                let Some(number) = value["number"].as_str().and_then(Decimal::read) else {
                    continue;
                };
                let kind = value["type"].as_str().unwrap_or_default();
                let (power, of) = match kind {
                    "IFCAREAMEASURE" => (2, units.square_metres),
                    "IFCVOLUMEMEASURE" => (3, units.cubic_metres),
                    "IFCCOUNTMEASURE" | "IFCINTEGER" => continue,
                    _ => (1, Some(units.metres)),
                };
                let number = number.value();
                let is_old = |(size, n): &(f64, i32)| {
                    let old = of.map_or(f64::NAN, |of| size * units.metres.powi(*n) / of);
                    *n == power && old != 0.0 && (number - old).abs() <= old.abs() * 1e-4
                };
                if sizes.iter().any(is_old) {
                    self.uncertain(
                        &p.number,
                        format!(
                            "the property {}.{} is the size of before",
                            set.said("name"),
                            p.said("name")
                        ),
                    );
                }
            }
        }
        Ok(())
    }

    /// The quantities of a wall made longer or shorter across itself, and its properties.
    pub fn made_before(&mut self, wall: &Record, s: &Straight, units: &Units) -> Done<()> {
        self.made_other(wall, s, units, false)
    }

    /// The same, for a wall cut across its length: what it was is told of the first part.
    pub fn made_cut(&mut self, wall: &Record, s: &Straight, units: &Units) -> Done<()> {
        self.made_other(wall, s, units, true)
    }

    fn made_other(
        &mut self,
        wall: &Record,
        s: &Straight,
        units: &Units,
        lengthwise: bool,
    ) -> Done<()> {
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
        if let [prism] = b.prisms(wall)?.as_slice() {
            let plan = s.plan(open(&prism.corners));
            let long = if lengthwise { plan.along } else { plan.across };
            let (long, high, flat) = (
                long.1 - long.0,
                prism.to - prism.from,
                area(open(&prism.corners)),
            );
            let sizes = [(long, 1), (long * high, 2), (flat, 2), (flat * high, 3)];
            self.properties_of_before(wall, &sizes, units)?;
        }
        self.told(wall)
    }

    /// The quantities of the storey and the building a wall is in, whose outline changed with it.
    pub fn outline_changed(&mut self, wall: &Record) -> Done<()> {
        let b = self.building;
        let up = |n: &str| -> Option<String> {
            let inside = b.relations(n, "Contained", "objects");
            if let Some(r) = inside.first() {
                return Some(r.said("structure").to_string());
            }
            let part = b.relations(n, "Aggregates", "parts");
            part.first().map(|r| r.said("whole").to_string())
        };
        let mut at = up(&wall.number);
        for _ in 0..50 {
            let Some(n) = at else { break };
            for d in b.relations(&n, "Defines", "objects") {
                let set = b.get(d.said("definition"))?;
                if set.class == "QuantitySet" {
                    self.uncertain(
                        &set.number,
                        format!(
                            "the quantities {} are of {n}, whose outline changed with the wall",
                            set.said("name")
                        ),
                    );
                }
            }
            at = up(&n);
        }
        Ok(())
    }

    /// The area, the way round and the volume of a room or a floor, where the old ones are
    /// what its old outline gives.
    pub fn outline_quantities(
        &mut self,
        beside: &Beside,
        s: &Straight,
        by: Decimal,
        units: &Units,
    ) -> Done<()> {
        let b = self.building;
        let (old, new) = (&beside.expanded(s).0, beside.moved(s, by.value()));
        let height = beside.prism.to - beside.prism.from;
        let wide = span(old.iter().map(|c| dot(*c, s.across)));
        let wide = wide.1 - wide.0;
        // What its holes take from it, where all of them are measured.
        let mut holes = Some(0.0);
        for v in b.relations(&beside.thing.number, "Voids", "element") {
            let of = b.prisms(&b.get(v.said("opening"))?);
            holes = match (holes, of) {
                (Some(sum), Ok(all)) => Some(sum + all.iter().map(|p| p.area()).sum::<f64>()),
                _ => None,
            };
        }
        for d in b.relations(&beside.thing.number, "Defines", "objects") {
            let set = b.get(d.said("definition"))?;
            let shared = d.list("objects").len() > 1
                || b.relations(&set.number, "Defines", "definition").len() > 1;
            for q in set.list("quantities").iter().filter_map(|n| b.find(n)) {
                let content = q.said("content").to_string();
                let name = match q.class.as_str() {
                    "Quantity" => q.said("name").to_string(),
                    _ => step_text::said(
                        arguments(&content)
                            .first()
                            .map_or("", |n| n.trim_matches('\'')),
                    ),
                };
                let less = match (name.starts_with("Net"), holes) {
                    (true, Some(holes)) => holes,
                    _ => 0.0,
                };
                let flat = name.ends_with("Area")
                    && !["Wall", "Side", "Opening", "Window"]
                        .iter()
                        .any(|w| name.contains(w));
                let sizes = if flat && q.class == "Quantity" {
                    (area(old) - less, area(&new) - less)
                } else if name.ends_with("Perimeter") {
                    (perimeter(old), perimeter(&new))
                } else if name.ends_with("Volume") && beside.prism.clipped {
                    self.uncertain(
                        &q.number,
                        format!(
                            "the quantity {}.{name} is that of the old outline: a clip takes from the room",
                            set.said("name")
                        ),
                    );
                    continue;
                } else if name.ends_with("Volume") {
                    ((area(old) - less) * height, (area(&new) - less) * height)
                } else if q.said("keyword") == "IFCQUANTITYLENGTH" {
                    let amount = b.number_of(&q, "amount")?;
                    if (amount - wide).abs() <= wide * 1e-4 && (wide - height).abs() > wide * 1e-4 {
                        self.uncertain(
                            &q.number,
                            format!(
                                "the quantity {}.{name} is the size of before",
                                set.said("name")
                            ),
                        );
                    }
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
        let sizes = [
            (wide, 1),
            (perimeter(old), 1),
            (area(old), 2),
            (area(old) * height, 3),
        ];
        self.properties_of_before(&beside.thing, &sizes, units)?;
        self.told(&beside.thing)
    }

    /// Relations of a thing that were made from its size, or of which nothing is
    /// known.
    pub fn told(&mut self, thing: &Record) -> Done<()> {
        let b = self.building;
        let whose = match thing.class.as_str() {
            "Space" => format!("a boundary of the {}", thing.called()),
            _ => format!("a boundary between a space and the {}", thing.called()),
        };
        for n in b.boundaries(&thing.number) {
            self.boundary(&n, format!("{whose}, drawn at its old size"));
        }
        for r in b.referrers(&thing.number) {
            if b.document.class(r) != "Other" {
                continue;
            }
            let n = b.document.id(r).unwrap_or_default();
            let kind = b.kind(n);
            let no_size = [
                BOUNDARY,
                "IFCRELASSOCIATES",
                "IFCRELASSIGNS",
                "IFCRELDECLARES",
                "IFCRELREFERENCED",
            ];
            if !no_size.iter().any(|k| kind.starts_with(k)) {
                self.uncertain(
                    n,
                    format!(
                        "it refers to the {}, and its kind is not looked into",
                        thing.called()
                    ),
                );
            }
        }
        Ok(())
    }

    /// A quantity computed again, when the old one is what the old size gives.
    pub fn quantity(
        &mut self,
        set: &Record,
        q: &Record,
        shared: bool,
        (from, to): (f64, f64),
        exact: Option<Decimal>,
        units: &Units,
    ) -> Done<()> {
        let metres = match q.said("keyword") {
            "IFCQUANTITYLENGTH" => Some(units.metres),
            "IFCQUANTITYAREA" => units.square_metres,
            _ => units.cubic_metres,
        };
        let power = match q.said("keyword") {
            "IFCQUANTITYLENGTH" => 1,
            "IFCQUANTITYAREA" => 2,
            _ => 3,
        };
        let name = format!("{}.{}", set.said("name"), q.said("name"));
        let said = q.said("amount");
        let amount = Decimal::read(said).map_or(f64::NAN, Decimal::value);
        // From the unit of length of the file to the unit of the quantity.
        let factor = metres.map(|m| units.metres.powi(power) / m);
        // The old one may be rounded: to half of its last place.
        let places = said
            .split_once('.')
            .map_or(0, |x| x.1.trim_end_matches('0').len());
        let close = |f: f64| {
            (amount - from * f).abs()
                <= (from * f).abs() * 1e-6 + 0.5000001 * 10f64.powi(-(places as i32))
                && (amount - from * f).abs() <= (from * f).abs() * 0.01
        };
        match factor {
            Some(f) if !shared && q.text("unit").is_none() && close(f) => {
                let by = match exact {
                    Some(d) if power == 1 => Some(d),
                    _ => Decimal::near((to - from) * f),
                };
                let Some(by) = by else {
                    return refuse(format!("the quantity {name} has too many digits"));
                };
                let own = self.own(&set.number, &q.number)?;
                let fresh = more(said, by)?;
                self.set(&own, "amount", fresh.into());
            }
            _ => self.uncertain(
                &q.number,
                format!(
                    "the quantity {name} is {said}, {}",
                    match shared {
                        true => "for several things at once, and was made from the old size",
                        false => "which is not what the old size gives: it was not computed again",
                    }
                ),
            ),
        }
        Ok(())
    }

    /// The net area and volume of a wall, when the gross ones less its holes
    /// are what the file says they are.
    fn wall_quantities(
        &mut self,
        hole: &Hole,
        wall: &Record,
        before: [f64; 3],
        after: [f64; 3],
        units: &Units,
    ) -> Done<()> {
        let b = self.building;
        for d in b.relations(&wall.number, "Defines", "objects") {
            let set = b.get(d.said("definition"))?;
            let all: Vec<Record> = set
                .list("quantities")
                .iter()
                .filter_map(|n| b.find(n))
                .collect();
            let amount = |name: &str| {
                let q = all.iter().find(|q| q.said("name") == name)?;
                Some(Decimal::read(q.said("amount"))?.value())
            };
            let shared = d.list("objects").len() > 1
                || b.relations(&set.number, "Defines", "definition").len() > 1;
            // How thick the wall is where the hole is.
            let across = cross(UP, hole.wide);
            let thick = hole.prisms.as_ref().ok().and_then(|p| {
                let s = stretches(p, hole.body.solid.middle(), across, 0.0);
                let depth = hole.body.solid.extent(across)?;
                s.into_iter()
                    .find(|s| overlap(*s, (depth.0, depth.1), 0.0))
                    .map(length)
            });
            let others = b.neighbours(wall, &hole.opening.number);
            let area = |s: [f64; 3]| s[0] * s[1];
            let holes = others.0.iter().try_fold(area(before), |sum, (_, s)| {
                let (w, h) = (s.extent(hole.wide)?, s.extent(UP)?);
                Some(sum + (w.1 - w.0) * (h.1 - h.0))
            });
            let holes = holes.filter(|_| others.1.is_empty());
            for (net, gross) in [
                ("NetSideArea", "GrossSideArea"),
                ("NetVolume", "GrossVolume"),
            ] {
                let Some(q) = all.iter().find(|q| q.said("name") == net) else {
                    continue;
                };
                let volume = net == "NetVolume";
                let t = if volume { thick } else { Some(1.0) };
                let unit = if volume {
                    units.cubic_metres
                } else {
                    units.square_metres
                };
                let factor = unit.map(|u| units.metres.powi(if volume { 3 } else { 2 }) / u);
                let sure = match (amount(gross), amount(net), holes, t, factor) {
                    (Some(g), Some(n), Some(a), Some(t), Some(f))
                        if !shared && q.text("unit").is_none() =>
                    {
                        ((g - n - a * t * f).abs() <= g.abs() * 1e-4).then_some(t * f)
                    }
                    _ => None,
                };
                let by = sure.and_then(|x| Decimal::near((area(before) - area(after)) * x));
                match by {
                    Some(by) => {
                        let own = self.own(&set.number, &q.number)?;
                        let fresh = more(q.said("amount"), by)?;
                        self.set(&own, "amount", fresh.into());
                    }
                    None => self.uncertain(
                        &q.number,
                        format!(
                            "the quantity {}.{net} is {}, made with the old hole: it was not computed again, since {}",
                            set.said("name"),
                            q.said("amount"),
                            match shared {
                                true => "several things share it",
                                false => "it is not the gross one less the holes as they are measured here",
                            }
                        ),
                    ),
                }
            }
        }
        Ok(())
    }
}
