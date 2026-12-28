//! How a door opens, where the file says it: the door itself, or its type.

use serde_json::Value;

use crate::building::{Done, Record, refuse};
use crate::draft::Draft;
use crate::format::Version;
use crate::geometry::is_body;

/// The ways of opening that can be asked for, each with its name in the files, and
/// the later one where IFC4X3 renamed it.
const SWINGS: [(&str, &str, &str); 6] = [
    ("SingleLeft", "SINGLE_SWING_LEFT", "SINGLE_SWING_LEFT"),
    ("SingleRight", "SINGLE_SWING_RIGHT", "SINGLE_SWING_RIGHT"),
    (
        "Double",
        "DOUBLE_DOOR_SINGLE_SWING",
        "DOUBLE_PANEL_SINGLE_SWING",
    ),
    ("SlidingLeft", "SLIDING_TO_LEFT", "SLIDING_TO_LEFT"),
    ("SlidingRight", "SLIDING_TO_RIGHT", "SLIDING_TO_RIGHT"),
    (
        "DoubleSliding",
        "DOUBLE_DOOR_SLIDING",
        "DOUBLE_PANEL_SLIDING",
    ),
];

/// The swing's name in a file of `version`.
fn written(swing: &str, version: Version) -> Option<String> {
    let (_, old, new) = SWINGS.iter().find(|s| s.0 == swing)?;
    let name = if version == Version::Ifc4x3 { new } else { old };
    Some(format!(".{name}."))
}

fn is_said(operation: Option<&str>) -> bool {
    !matches!(operation, None | Some(".NOTDEFINED."))
}

impl Draft<'_> {
    /// The type of a door, when it says how the door opens.
    pub fn swinging_type(&self, door: &Record) -> Option<Record> {
        let b = self.building;
        (b.relations(&door.number, "Typed", "objects").iter())
            .filter_map(|r| b.find(r.said("type")))
            .find(|t| {
                matches!(t.class.as_str(), "DoorType" | "DoorStyle") && is_said(t.text("operation"))
            })
    }

    /// Says that a door opens otherwise.
    pub fn swing(&mut self, door: &Record, swing: &str) -> Done<()> {
        let b = self.building;
        let Some(new) = written(swing, b.version) else {
            return refuse(format!("{swing} is no way to open that is known here"));
        };
        let of_type = self.swinging_type(door);
        match &of_type {
            Some(t) => {
                if t.text("operation") == Some(new.as_str()) {
                    return Ok(());
                }
                let own = self.alone(door, "Typed", "type", &t.number, false)?;
                if own != t.number && b.version == Version::Ifc2x3 {
                    self.own_sets(t, &own)?;
                }
                self.set(&own, "operation", new.into());
            }
            None if b.version == Version::Ifc2x3 => {
                return refuse(format!(
                    "nothing in the file says how the {} opens: in IFC2X3 its type does, and it has none that says it",
                    door.called()
                ));
            }
            None => {
                if door.text("operation") == Some(new.as_str()) {
                    return Ok(());
                }
                self.set(&door.number, "operation", new.into());
                if door.text("ownOperation").is_some() {
                    self.set(&door.number, "ownOperation", Value::Null);
                }
            }
        }
        for r in b.representations(door)? {
            let items = r.list("items");
            let plain = items.len() == 1 && b.get(&items[0])?.class == "Extrusion";
            if !plain {
                let what = if is_body(&r) {
                    "body"
                } else {
                    "drawing in plan"
                };
                self.uncertain(
                    &r.number,
                    format!(
                        "the {what} of the {} may show it open the old way",
                        door.called()
                    ),
                );
            }
        }
        Ok(())
    }

    /// In IFC2X3 a set of properties belongs to one type: the copy of a type gets
    /// copies of its sets.
    fn own_sets(&mut self, old: &Record, copy: &str) -> Done<()> {
        let mut sets = Vec::new();
        for n in old.list("propertySets") {
            let set = self.building.get(&n)?;
            let new = self.copy(&n)?;
            if set.class == "Other" {
                // `('GlobalId', …`: a set of a kind that is not described here.
                let content = set.said("content");
                let from = content.find('\'').map(|n| n + 1);
                let id = from.and_then(|f| content.get(f..f + 22));
                let (Some(from), Some(id)) =
                    (from, id.filter(|i| crate::identity::is_global_id(i)))
                else {
                    return refuse(format!(
                        "the type {} has {n}, whose identity is not found: it cannot be copied for one door",
                        old.number
                    ));
                };
                let fresh = self.identity(&["copy", id]);
                let text = format!("{}{fresh}{}", &content[..from], &content[from + 22..]);
                self.set(&new, "content", text.into());
            }
            sets.push(new);
        }
        self.set(copy, "propertySets", sets.into());
        Ok(())
    }
}
