use super::*;
use crate::compare;

const SHOP: &str = "Model Till, version 1.

A Currency is one of:
  - EUR
  - USD

A Buyer has:
  - email: text of at most 80 characters
  - points: integer from 0 to 100, initially 0
  - note: optional text of at most 40 characters

A Sale has:
  - total: integer from 0 to 5000
  - currency: Currency

State machine Steps for a Sale:
  - states: Draft (initial), Placed, Paid
  - on place, Draft becomes Placed
  - on pay, Placed becomes Paid
";

fn of(old: &str, new: &str) -> Vec<StoredElement> {
    let (o, n) = (tuml::parse(old).unwrap(), tuml::parse(new).unwrap());
    stored(&compare(&o, &n).unwrap()).unwrap()
}

/// What becomes of one element when `from` is written `to`.
fn fate(from: &str, to: &str, element: &str) -> StoredElement {
    assert!(SHOP.contains(from), "{from}");
    let all = of(SHOP, &SHOP.replace(from, to));
    let mut found = all.iter().filter(|s| s.name == element);
    let one = found
        .next()
        .unwrap_or_else(|| panic!("{element}: {all:#?}"));
    assert!(found.next().is_none(), "{element} twice: {all:#?}");
    one.clone()
}

#[test]
fn nothing_changes_and_everything_is_kept() {
    let all = of(SHOP, SHOP);
    assert!(all.iter().all(|s| s.fate == Fate::Kept), "{all:#?}");
    let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
    for n in ["Buyer", "email", "Sale", "total", "Draft", "Paid", "EUR"] {
        assert!(names.contains(&n), "{n}: {names:?}");
    }
}

#[test]
fn an_attribute_has_the_fate_of_its_values() {
    let points = "points: integer from 0 to 100, initially 0";
    let email = "email: text of at most 80 characters";
    let note = "note: optional text of at most 40 characters";
    for (from, to, name, want) in [
        (
            points,
            "points: integer from 0 to 50, initially 0",
            "points",
            Fate::Doubtful,
        ),
        (
            points,
            "points: integer from 1 to 100, initially 1",
            "points",
            Fate::Doubtful,
        ),
        (
            points,
            "points: integer from 0 to 200, initially 0",
            "points",
            Fate::Kept,
        ),
        // Another start is of new objects only.
        (
            points,
            "points: integer from 0 to 100, initially 5",
            "points",
            Fate::Kept,
        ),
        (points, "points: decimal", "points", Fate::Transformed),
        (
            email,
            "email: text of at most 40 characters",
            "email",
            Fate::Doubtful,
        ),
        (
            email,
            "email: text of at most 90 characters",
            "email",
            Fate::Kept,
        ),
        (
            email,
            "email: list of text of at most 80 characters",
            "email",
            Fate::Transformed,
        ),
        (
            note,
            "note: text of at most 40 characters",
            "note",
            Fate::Doubtful,
        ),
    ] {
        let s = fate(from, to, name);
        assert_eq!(s.fate, want, "{to}");
        assert_eq!(s.owner.as_deref(), Some("Buyer"));
        // What was and is allowed is told where it matters.
        let told = matches!(want, Fate::Doubtful | Fate::Transformed);
        assert_eq!((s.old.is_some(), s.new.is_some()), (told, told), "{to}");
    }
    let s = fate(
        points,
        "points: integer from 0 to 50, initially 0",
        "points",
    );
    assert!(s.old.unwrap().contains("from 0 to 100"));
    assert!(s.new.unwrap().contains("from 0 to 50"));
}

#[test]
fn a_new_attribute_needs_a_value_only_where_objects_are_and_nothing_gives_one() {
    let after = "  - total: integer from 0 to 5000\n";
    for (line, want) in [
        ("  - weight: integer from 0 to 9\n", Fate::Unfilled),
        (
            "  - weight: integer from 0 to 9, initially 0\n",
            Fate::Created,
        ),
        ("  - weight: optional integer from 0 to 9\n", Fate::Created),
    ] {
        assert_eq!(fate(after, &format!("{after}{line}"), "weight").fate, want);
    }
    // Of a class that is new too, nothing is stored.
    let new = format!("{SHOP}\nA Parcel has:\n  - weight: integer from 0 to 9\n");
    let all = of(SHOP, &new);
    for n in ["Parcel", "weight"] {
        let s = all.iter().find(|s| s.name == n).unwrap();
        assert_eq!(s.fate, Fate::Created, "{n}");
    }
}

#[test]
fn what_is_gone_is_lost_and_what_is_renamed_is_kept() {
    let gone = fate(
        "  - note: optional text of at most 40 characters\n",
        "",
        "note",
    );
    assert_eq!(gone.fate, Fate::Dropped);
    let s = fate("points:", "credits:", "points");
    assert_eq!(
        (s.fate, s.now.as_deref()),
        (Fate::Relabelled, Some("credits"))
    );
    // It is told once, first, and what is kept last.
    let all = of(
        SHOP,
        &SHOP.replace("  - note: optional text of at most 40 characters\n", ""),
    );
    assert_eq!(all[0].name, "note");
    assert_eq!(all.last().unwrap().fate, Fate::Kept);
}

#[test]
fn objects_in_a_state_that_is_gone_must_be_put_in_another() {
    let new = SHOP
        .replace(", Placed, Paid", ", Placed")
        .replace("  - on pay, Placed becomes Paid\n", "");
    let all = of(SHOP, &new);
    let of = |n: &str| all.iter().find(|s| s.name == n).unwrap().fate.clone();
    assert_eq!(of("Paid"), Fate::Transformed);
    assert_eq!(of("Placed"), Fate::Kept);
}

#[test]
fn a_value_of_an_enumeration_that_is_gone_may_be_stored() {
    assert_eq!(fate("  - USD\n", "", "USD").fate, Fate::Doubtful);
    assert_eq!(
        fate("  - USD\n", "  - USD\n  - GBP\n", "GBP").fate,
        Fate::Created
    );
}

/// The database holds the name itself, unlike that of a class or attribute.
#[test]
fn a_state_or_a_value_with_a_new_name_must_be_converted() {
    let new = SHOP.replace("Placed", "Ordered").replace("USD", "Dollar");
    let all = of(SHOP, &new);
    for (name, now) in [("Placed", "Ordered"), ("USD", "Dollar")] {
        let s = all.iter().find(|s| s.name == name).unwrap();
        assert_eq!((&s.fate, s.now.as_deref()), (&Fate::Transformed, Some(now)));
    }
}

#[test]
fn an_object_may_break_a_new_rule() {
    let new = format!("{SHOP}\nRule \"small\" for a Sale:\n  the total is at most 900.\n");
    let all = of(SHOP, &new);
    let of = |n: &str| all.iter().find(|s| s.name == n).unwrap().fate.clone();
    assert_eq!(of("Sale"), Fate::Doubtful);
    assert_eq!(of("Buyer"), Fate::Kept);
}

/// Every hazard of a change to stored data is of an element that is not
/// told to be kept, on every pair of domain models before and after.
#[test]
fn no_hazard_to_stored_data_is_of_what_is_kept() {
    let shop = include_str!("../../../../model/domain/shop.tuml");
    let refunds = include_str!("../../../../model/fixtures/shop-refunds.tuml");
    let mut seen = 0;
    for (old, new) in [(shop, refunds), (refunds, shop)] {
        let (o, n) = (tuml::parse(old).unwrap(), tuml::parse(new).unwrap());
        let c = compare(&o, &n).unwrap();
        let all = stored(&c).unwrap();
        for h in crate::risk::every_hazard(&c) {
            if h.category != crate::risk::Category::Data {
                continue;
            }
            let i = &c.items[h.item];
            let e = i.before.as_ref().or(i.after.as_ref()).unwrap();
            // A rule is stored nowhere: its class is told of.
            let name = match e.kind {
                ElementKind::Rule => e.owner.clone(),
                _ => plain(e),
            };
            let told = all.iter().filter(|s| s.name == name);
            assert!(
                told.clone()
                    .any(|s| !matches!(s.fate, Fate::Kept | Fate::Created)),
                "{}: {:?}",
                h.sentence,
                told.collect::<Vec<_>>()
            );
            seen += 1;
        }
    }
    assert!(seen > 0);
}

/// And the other way: what may not fit, or must be converted, is warned of.
#[test]
fn what_is_told_of_an_attribute_is_a_hazard_too() {
    let points = "points: integer from 0 to 100, initially 0";
    let email = "email: text of at most 80 characters";
    let note = "note: optional text of at most 40 characters";
    let free = SHOP.replace(points, "points: integer, initially 0");
    let long = SHOP.replace(email, "email: text of at most 254 characters");
    for (old, from, to) in [
        (SHOP, points, "points: integer from 0 to 50, initially 0"),
        (&free, "points: integer, initially 0", points),
        (SHOP, points, "points: decimal"),
        (SHOP, email, "email: text of at most 40 characters"),
        (
            SHOP,
            email,
            "email: text of at least 3 and at most 80 characters",
        ),
        (
            &long,
            "email: text of at most 254 characters",
            "email: email address",
        ),
        (SHOP, note, "note: text of at most 40 characters"),
        (SHOP, &format!("  - {note}\n"), ""),
    ] {
        assert!(old.contains(from), "{from}");
        let new = old.replace(from, to);
        let (o, n) = (tuml::parse(old).unwrap(), tuml::parse(&new).unwrap());
        let c = compare(&o, &n).unwrap();
        let first = stored(&c).unwrap().remove(0);
        assert!(
            rank(&first.fate) <= rank(&Fate::Doubtful),
            "{to}: {first:?}"
        );
        let data = crate::risk::Category::Data;
        let all = crate::risk::every_hazard(&c);
        assert!(all.iter().any(|h| h.category == data), "{to}: {all:#?}");
    }
}
