//! Objects that belong to one of two owners (`A Load belongs to a Floor or
//! a Wall.`): the ends at the owners of a class's associations, which the
//! gate checks (S.Owners, `lean/Qed/Gate/Owners.lean`) and every target
//! reads the same way.

use crate::ir::{AssociationEnd, Class, Model};

/// The end at each owner of a class, in the order the owners are named:
/// the end of an association of two ends whose other end is at the class.
/// An owner the model relates to the class by no such association is left
/// out (the gate refuses it).
pub fn ends<'m>(model: &'m Model, class: &Class) -> Vec<&'m AssociationEnd> {
    class
        .owners
        .iter()
        .filter_map(|o| {
            model.associations.iter().find_map(|a| match &a.ends[..] {
                [x, y] if &x.participant == o && y.participant == class.id => Some(x),
                [x, y] if &y.participant == o && x.participant == class.id => Some(y),
                _ => None,
            })
        })
        .collect()
}
