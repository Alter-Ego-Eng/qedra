//! What depends on a size, in words or in numbers: quantities computed again where
//! the old ones follow from the old size, and all else told.

use crate::building::{Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::cross;
use crate::number::Decimal;
use crate::openings::{Hole, Move, UP, length, more, overlap, stretches, sum};
use crate::units::Units;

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
                for p in set.list("properties").iter().filter_map(|n| b.find(n)) {
                    let value = p.fields.get("value").and_then(|v| v["number"].as_str());
                    let Some(value) = value.and_then(Decimal::read) else {
                        continue;
                    };
                    let old = before[changed];
                    if (value.value() - old).abs() <= old.abs() * 1e-6 {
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
        for bound in b.relations(&wall.number, "Boundary", "element") {
            if bound.text("geometry").is_some() {
                self.uncertain(
                    &bound.number,
                    "a boundary between a space and the wall, drawn when the hole had its old size",
                );
            }
        }
        for whole in b.relations(&wall.number, "Aggregates", "whole") {
            self.uncertain(
                &whole.number,
                "the wall has parts drawn on their own, which the hole may not cut",
            );
        }
        self.wall_quantities(hole, wall, before, after, units)
    }

    /// Relations of a thing that were made from its size, or of which nothing is
    /// known.
    pub fn told(&mut self, thing: &Record) -> Done<()> {
        let b = self.building;
        for r in b.referrers(&thing.number) {
            let n = b.document.id(r).unwrap_or_default();
            match b.document.class(r) {
                "Boundary" if b.at(r).text("geometry").is_some() => self.uncertain(
                    n,
                    format!(
                        "a boundary between a space and the {}, drawn at its old size",
                        thing.called()
                    ),
                ),
                "Other" => {
                    let kind = b.kind(n);
                    let no_size = [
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
                _ => {}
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
