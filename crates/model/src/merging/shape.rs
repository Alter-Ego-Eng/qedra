//! How each property of a model merges, read from the metamodel
//! (`model/self/qed.tuml` with its packages), never from a list per class:
//!
//! - a class whose objects can be told apart has an identity: its attribute
//!   of type `identifier`, or the one a rule says no two of a list share
//!   (`no two slots have the same feature`). Its objects are parts, matched
//!   by identity and merged property by property;
//! - a list of texts or of references is merged item by item: what one side
//!   adds is added, what one side removes is removed;
//! - any other value (a range, a type, a condition, a list of effects) has
//!   no identity, and merges whole: where both sides change it differently,
//!   nobody but them can say what is meant.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::ir::{AttrKind, Class, Expr, Model, PrimType, TypeRef};
use crate::metamodels;

/// How a property merges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Way {
    /// Parts of the class named, each with an identity; one at most when
    /// `single`.
    Parts { class: String, single: bool },
    /// Texts or references, item by item.
    Items,
    /// A value, whole.
    Whole,
}

#[derive(Debug)]
pub(super) struct Property {
    pub name: String,
    pub way: Way,
}

#[derive(Debug)]
pub(super) struct Shape {
    /// The attribute that tells its objects apart.
    pub identity: String,
    pub properties: Vec<Property>,
}

/// The shape of each class whose objects have an identity, and of `Model`.
pub(super) fn shapes() -> &'static BTreeMap<String, Shape> {
    static SHAPES: OnceLock<BTreeMap<String, Shape>> = OnceLock::new();
    SHAPES.get_or_init(|| of(metamodels::qed()))
}

/// The attributes that hold ids, by class: an identifier or a reference.
pub(super) fn references() -> &'static BTreeMap<String, BTreeMap<String, Holds>> {
    static HOLDS: OnceLock<BTreeMap<String, BTreeMap<String, Holds>>> = OnceLock::new();
    HOLDS.get_or_init(|| {
        let m = metamodels::qed();
        m.classes
            .iter()
            .map(|c| {
                let of = all(m, c).map(|a| (a.name.clone(), holds(&c.name, a)));
                (c.name.clone(), of.collect())
            })
            .collect()
    })
}

/// What an attribute of the metamodel holds, to walk a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Holds {
    /// The id of an element, its own or another's.
    Id { own: bool },
    /// Objects of a class, or of the kinds of an abstract one.
    Objects(String),
    /// Anything else.
    Plain,
}

fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// The attributes of a class, those of its superclasses first.
fn all<'m>(m: &'m Model, c: &'m Class) -> Box<dyn Iterator<Item = &'m crate::ir::Attribute> + 'm> {
    let own = c.attrs.iter();
    let above = c.superclass.as_ref();
    match above.and_then(|s| m.classes.iter().find(|k| k.id == *s)) {
        Some(s) => Box::new(all(m, s).chain(own)),
        None => Box::new(own),
    }
}

/// Attributes the metamodel declares as texts, since what they name may be
/// of several classes, that hold ids of elements all the same.
const IDS_AS_TEXTS: &[(&str, &str)] = &[
    ("Requirement", "satisfiedBy"),
    ("Slot", "feature"),
    ("ObjectDatum", "instance"),
];

fn holds(class: &str, a: &crate::ir::Attribute) -> Holds {
    if IDS_AS_TEXTS.contains(&(class, a.name.as_str())) {
        return Holds::Id { own: false };
    }
    match &a.r#type {
        TypeRef::PrimTypeRef { prim: PrimType::Id } => Holds::Id { own: true },
        TypeRef::ClassTypeRef { .. } if a.kind == AttrKind::Ref => Holds::Id { own: false },
        TypeRef::ClassTypeRef { target } => Holds::Objects(last(target).to_string()),
        _ => Holds::Plain,
    }
}

/// The attribute that tells the objects of `c` apart, if any.
fn identity(m: &Model, c: &Class) -> Option<String> {
    let own = c.attrs.iter().find(|a| {
        a.kind == AttrKind::Value
            && matches!(a.r#type, TypeRef::PrimTypeRef { prim: PrimType::Id })
            && a.multiplicity.lower == 1
    });
    if let Some(a) = own {
        return Some(a.name.clone());
    }
    m.classes
        .iter()
        .flat_map(|k| &k.invariants)
        .find_map(|i| match &i.expr {
            Expr::Distinct {
                list, filter, same, ..
            } if matches!(**filter, Expr::BoolLit { value: true }) => {
                let lists = m.classes.iter().flat_map(|k| &k.attrs);
                let of = lists.into_iter().find(|a| a.id == *list)?;
                let TypeRef::ClassTypeRef { target } = &of.r#type else {
                    return None;
                };
                let Expr::Binary { lhs, .. } = &**same else {
                    return None;
                };
                match &**lhs {
                    Expr::Member { attr, .. } if *target == c.id => Some(last(attr).to_string()),
                    _ => None,
                }
            }
            _ => None,
        })
}

fn of(m: &Model) -> BTreeMap<String, Shape> {
    let identities: BTreeMap<&str, String> = m
        .classes
        .iter()
        .filter_map(|c| Some((c.name.as_str(), identity(m, c)?)))
        .collect();
    let mut out = BTreeMap::new();
    for c in &m.classes {
        let identity = match identities.get(c.name.as_str()) {
            Some(i) => i.clone(),
            None if c.name == "Model" => "name".into(),
            None => continue,
        };
        let properties = all(m, c)
            .filter(|a| a.name != identity || c.name == "Model")
            .map(|a| {
                let single = a.multiplicity.upper == Some(1);
                let way = match &a.r#type {
                    TypeRef::ClassTypeRef { target }
                        if a.kind == AttrKind::Value && identities.contains_key(last(target)) =>
                    {
                        Way::Parts {
                            class: last(target).to_string(),
                            single,
                        }
                    }
                    TypeRef::ClassTypeRef { .. } if a.kind == AttrKind::Ref && !single => {
                        Way::Items
                    }
                    TypeRef::PrimTypeRef { .. } if !single => Way::Items,
                    _ => Way::Whole,
                };
                Property {
                    name: a.name.clone(),
                    way,
                }
            })
            .collect();
        out.insert(
            c.name.clone(),
            Shape {
                identity,
                properties,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(class: &str, property: &str) -> Way {
        let s = &shapes()[class];
        let p = s.properties.iter().find(|p| p.name == property);
        p.unwrap_or_else(|| panic!("{class}.{property}"))
            .way
            .clone()
    }

    #[test]
    fn the_metamodel_says_how_each_property_merges() {
        let parts = |class: &str, single| Way::Parts {
            class: class.into(),
            single,
        };
        assert_eq!(way("Model", "classes"), parts("Class", false));
        assert_eq!(way("Model", "instances"), parts("Instance", false));
        assert_eq!(way("Class", "statemachine"), parts("StateMachine", true));
        assert_eq!(way("Instance", "slots"), parts("Slot", false));
        assert_eq!(way("Class", "owners"), Way::Items);
        assert_eq!(way("Requirement", "satisfiedBy"), Way::Items);
        for (c, p) in [
            ("Attribute", "range"),
            ("Transition", "effect"),
            ("Transition", "event"),
            ("Operation", "params"),
            ("Operation", "cases"),
            ("Model", "version"),
        ] {
            assert_eq!(way(c, p), Way::Whole, "{c}.{p}");
        }
        assert_eq!(shapes()["Slot"].identity, "feature");
        assert!(
            !shapes().contains_key("Parameter"),
            "a parameter is a value"
        );
    }
}
