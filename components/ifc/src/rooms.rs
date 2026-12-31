//! A room whose body is an extrusion under a clip (a roof that slopes over it), and a room
//! drawn as a rectangle that is to get corners: what the move of a wall needs to edit them.

use serde_json::{Value, json};

use crate::beside::Beside;
use crate::building::{Building, Done, Record, refuse};
use crate::draft::Draft;
use crate::geometry::{Frame, dot};
use crate::number::Decimal;
use crate::walls::Straight;

impl Building {
    /// The extrusion that is the body of a thing, drawn alone or under clips that take
    /// something from it: the representation it is in, the clips from the outside in, and the
    /// extrusion.
    pub fn body_chain(&self, thing: &Record) -> Done<(String, Vec<String>, Record)> {
        let bodies: Vec<Record> = (self.representations(thing)?.into_iter())
            .filter(crate::geometry::is_body)
            .collect();
        if let [r] = bodies.as_slice()
            && let [item] = r.list("items").as_slice()
        {
            let mut at = self.get(item)?;
            let (mut clips, mut left) = (Vec::new(), 100);
            while at.class == "Clipped" && left > 0 {
                if !at.said("operator").contains("DIFFERENCE") {
                    return refuse(format!(
                        "the body of the {} is joined of several",
                        thing.called()
                    ));
                }
                clips.push(at.number.clone());
                at = self.get(at.said("first"))?;
                left -= 1;
            }
            return Ok((
                r.number.clone(),
                clips,
                self.expect(&at.number, "Extrusion")?,
            ));
        }
        refuse(format!("the {} is not drawn as one body", thing.called()))
    }
}

impl Draft<'_> {
    /// Draws a room that is a rectangle as the polygon it is, with the corners that its move
    /// along a part of a wall needs: in the place of the profile, and the extrusion that
    /// holds it, nothing else changes.
    #[allow(clippy::too_many_arguments)]
    pub fn rectangle_to_polygon(
        &mut self,
        beside: &Beside,
        s: &Straight,
        by: Decimal,
        body: (&str, &[String], &Record),
        stands: &Frame,
        profile: &Record,
    ) -> Done<()> {
        let b = self.building;
        let (representation, clips, extrusion) = body;
        let flat = b.corners(profile)?;
        let (across, along) = (stands.local(s.across), stands.local(s.way));
        let by = by.value();
        let mut points: Vec<[f64; 2]> = Vec::new();
        for (i, p) in flat.iter().enumerate() {
            let goes = |yes: bool| if yes { by } else { 0.0 };
            let at = |dist: f64, yes: bool| {
                [
                    p[0] + dist * along[0] + goes(yes) * across[0],
                    p[1] + dist * along[1] + goes(yes) * across[1],
                ]
            };
            points.push(at(0.0, beside.corners.contains(&i)));
            for n in beside.notches.iter().filter(|n| n.edge == i) {
                for (u, yes) in &n.points {
                    points.push(at(u - dot(beside.prism.corners[i], s.way), *yes));
                }
            }
        }
        let text = |x: f64| -> Done<Value> {
            Decimal::near(x)
                .map(|d| Value::from(d.text(false)))
                .ok_or_else(|| {
                    crate::building::Refused::of(vec![
                        "a number of the file has too many digits".into(),
                    ])
                })
        };
        let mut names = Vec::new();
        for p in points.iter().chain(points.first()) {
            names.push(self.make("Point", json!({"coordinates": [text(p[0])?, text(p[1])?]}))?);
        }
        let curve = self.make("Polyline", json!({"points": names}))?;
        let mut outline = json!({"profileType": profile.said("profileType"), "curve": curve});
        if let Some(name) = profile.text("name") {
            outline["name"] = name.into();
        }
        let outline = self.make("Outline", outline)?;
        let shape = self.own(&beside.thing.number, beside.thing.said("shape"))?;
        let mut holder = self.own(&shape, representation)?;
        for c in clips {
            holder = self.own(&holder, c)?;
        }
        let extrusion = self.own(&holder, &extrusion.number)?;
        self.set(&extrusion, "profile", outline.into());
        Ok(())
    }
}
