//! Merging two changes of one model (step 61b): its laws, on the models and
//! recorded sessions of the repository, and each kind of conflict.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tuml::ir::Model;
use tuml::merging::{Merge, Take, merge, merge_taking};
use tuml::tuml::{parse_with, print, workspace};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ok(b: &str, o: &str, t: &str, used: &[Model]) -> Merge {
    merge(b, o, t, used).unwrap_or_else(|e| panic!("{e}\n--- ours\n{o}\n--- theirs\n{t}"))
}

/// Every law on one base and two changes of it.
fn laws(b: &str, o: &str, t: &str, used: &[Model], name: &str) {
    let ot = ok(b, o, t, used);
    let to = ok(b, t, o, used);
    assert_eq!(
        ot.conflicts.len(),
        to.conflicts.len(),
        "{name}: both orders"
    );
    for (x, y) in ot.conflicts.iter().zip(&to.conflicts) {
        assert_eq!(
            (&x.rule, &x.element, &x.property),
            (&y.rule, &y.element, &y.property)
        );
        assert_eq!(
            (&x.base, &x.ours, &x.theirs),
            (&y.base, &y.theirs, &y.ours),
            "{name}"
        );
    }
    assert_eq!(ot.surprising, to.surprising, "{name}");
    if ot.conflicts.is_empty() {
        assert_eq!(ot.text, to.text, "{name}: both orders give the same text");
        assert_eq!(parse_with(&ot.text, used).unwrap(), ot.model, "{name}");
        // Merged again with either side, nothing changes.
        assert_eq!(
            ok(b, &ot.text, t, used).text,
            ot.text,
            "{name}: merged again"
        );
    } else {
        assert!(
            parse_with(&ot.text, used).is_err(),
            "{name}: marks do not read"
        );
    }
}

/// Merging with nothing gives the change, as it was written.
fn identities(b: &str, o: &str, used: &[Model], name: &str) {
    for (x, y) in [(o, b), (b, o), (o, o)] {
        let m = ok(b, x, y, used);
        assert!(m.conflicts.is_empty(), "{name}: {:#?}", m.conflicts);
        assert_eq!(m.text, o, "{name}: the change as it was written");
        assert!(m.surprising.is_empty(), "{name}");
    }
}

fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    all.sort();
    for p in all {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "sessions") {
                models(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "tuml") {
            out.push(p);
        }
    }
}

/// A model text that reads, with what it uses.
fn read(p: &Path) -> Option<(String, Vec<Model>)> {
    let text = std::fs::read_to_string(p).ok()?;
    let used = workspace::used_models_of(p, text.clone()).ok()?;
    parse_with(&text, &used).ok()?;
    Some((text, used))
}

#[test]
fn merging_a_model_with_itself_gives_it_back() {
    let mut all = Vec::new();
    models(&root().join("model"), &mut all);
    let mut n = 0;
    for p in &all {
        if let Some((text, used)) = read(p) {
            identities(&text, &text, &used, &p.display().to_string());
            n += 1;
        }
    }
    assert!(n > 80, "{n} models read");
}

/// Every recorded session is a change of its model: merged with nothing, and
/// with every other change recorded on the same text.
#[test]
fn recorded_changes_keep_the_laws() {
    let mut by_base: BTreeMap<String, Vec<(String, String, PathBuf)>> = BTreeMap::new();
    let sessions = std::fs::read_dir(root().join("model/sessions")).unwrap();
    let mut sessions: Vec<PathBuf> = sessions.map(|e| e.unwrap().path()).collect();
    sessions.sort();
    let mut n = 0;
    for s in &sessions {
        let model = std::fs::read_to_string(s.join("model")).unwrap();
        let file = root().join(model.trim());
        let (Some((base, used)), Ok(after)) =
            (read(&file), std::fs::read_to_string(s.join("result.tuml")))
        else {
            continue;
        };
        if parse_with(&after, &used).is_err() {
            continue; // it uses another model since
        }
        let name = s.file_name().unwrap().to_string_lossy().into_owned();
        identities(&base, &after, &used, &name);
        by_base.entry(base).or_default().push((name, after, file));
        n += 1;
    }
    assert!(n > 100, "{n} sessions");
    for (base, all) in &by_base {
        for (i, (a, ours, file)) in all.iter().enumerate() {
            for (b, theirs, _) in &all[i + 1..] {
                let (_, used) = read(file).unwrap();
                laws(base, ours, theirs, &used, &format!("{a} + {b}"));
            }
        }
    }
}

/// Changes made of a model by taking one line of a list away, or by writing
/// one again with another number: every pair of them keeps the laws.
#[test]
fn made_pairs_of_changes_keep_the_laws() {
    for file in ["pump", "shop", "sampler"] {
        let (base, used) = read(&root().join(format!("model/domain/{file}.tuml"))).unwrap();
        let lines: Vec<&str> = base.lines().collect();
        let mut changed = Vec::new();
        for i in 0..lines.len() {
            let without: Vec<&str> = lines
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, l)| *l)
                .collect();
            let mut more = lines.clone();
            let again = lines[i].replacen("0", "1", 1);
            more[i] = &again;
            for text in [without, more] {
                let text = text.join("\n") + "\n";
                if text != base && parse_with(&text, &used).is_ok() {
                    changed.push(text);
                }
            }
        }
        assert!(changed.len() > 10, "{file}: {} changes", changed.len());
        // Some of all pairs, the same ones each time.
        for (i, o) in changed.iter().enumerate() {
            identities(&base, o, &used, &format!("{file} {i}"));
            let mut j = i + 1;
            while j < changed.len() {
                laws(&base, o, &changed[j], &used, &format!("{file} {i} + {j}"));
                j += 7;
            }
        }
    }
}

const ORDER: &str = "Model Shop, version 1.

An Order has:
> What a customer buys.
  - quantity: integer from 1 to 99, initially 1
  - note: text of at most 200 characters

Rule \"some\" for an Order:
  the quantity is at least 1.

A Status is one of: Open, Closed.
";

fn edit(from: &str, to: &str) -> String {
    let out = ORDER.replace(from, to);
    assert_ne!(out, ORDER, "{from}");
    out
}

fn rules(m: &Merge) -> Vec<(&str, &str, Option<&str>)> {
    let all = m.conflicts.iter();
    all.map(|c| (c.rule.as_str(), c.element.as_str(), c.property.as_deref()))
        .collect()
}

fn both(o: &str, t: &str) -> Merge {
    laws(ORDER, o, t, &[], "example");
    ok(ORDER, o, t, &[])
}

#[test]
fn two_attributes_added_to_one_class_merge_in_the_words_of_each() {
    let note = "  - note: text of at most 200 characters\n";
    let m = both(
        &edit(
            note,
            &format!("{note}  - zone:   text of at most 9 characters\n    > Where it goes.\n"),
        ),
        &edit(
            note,
            &format!("{note}  - area: integer from 0 to 5, initially 0\n"),
        ),
    );
    assert_eq!(rules(&m), []);
    assert!(m.text.contains("  - area: integer from 0 to 5, initially 0\n  - zone:   text of at most 9 characters\n    > Where it goes.\n"), "{}", m.text);
}

#[test]
fn two_properties_of_one_attribute_merge() {
    let m = both(
        &edit("to 99,", "to 500,"),
        &edit("initially 1\n", "initially 1\n    > How many.\n"),
    );
    assert_eq!(rules(&m), []);
    assert!(
        m.text
            .contains("  - quantity: integer from 1 to 500, initially 1\n    > How many.\n"),
        "{}",
        m.text
    );
}

#[test]
fn one_property_changed_differently_is_asked() {
    let m = both(&edit("to 99,", "to 500,"), &edit("to 99,", "to 50,"));
    assert_eq!(rules(&m), [("M.Property", "Order.quantity", Some("range"))]);
    let c = &m.conflicts[0];
    assert_eq!(
        c.base.as_deref(),
        Some("quantity: integer from 1 to 99, initially 1")
    );
    assert!(c.ours.as_ref().unwrap().contains("500") && c.theirs.as_ref().unwrap().contains("50,"));
    assert!(m.text.contains("<<<<<<< ours\nAn Order has:"), "{}", m.text);
}

#[test]
fn what_one_removes_and_the_other_changes_or_uses_is_asked() {
    let gone = edit("  - note: text of at most 200 characters\n", "");
    let changed = edit("at most 200", "at most 900");
    assert_eq!(
        rules(&both(&gone, &changed)),
        [("M.Removed", "Order.note", None)]
    );
    let used = format!("{ORDER}\nRule \"noted\" for an Order:\n  the note is not equal to \"\".\n");
    let m = both(&gone, &used);
    assert_eq!(rules(&m), [("M.Removed", "Order.note", None)]);
    assert_eq!(m.conflicts[0].dependents, ["Order.noted"]);
}

#[test]
fn one_name_for_two_new_classes_is_asked_and_the_same_class_twice_is_not() {
    let street = format!("{ORDER}\nAn Address has:\n  - street: text\n");
    let city = format!("{ORDER}\nAn Address has:\n  - city: text\n");
    assert_eq!(rules(&both(&street, &city)), [("M.Name", "Address", None)]);
    let m = both(&street, &street);
    assert_eq!(rules(&m), []);
    assert_eq!(m.notes, ["both add the same Address"]);
}

#[test]
fn a_rename_is_followed_in_what_the_other_side_adds() {
    let renamed = ORDER
        .replace("An Order", "A Purchase")
        .replace("an Order", "a Purchase")
        .replace("quantity", "count");
    let ruled = format!("{ORDER}\nRule \"few\" for an Order:\n  the quantity   is at most 90.\n");
    let m = both(&renamed, &ruled);
    assert_eq!(rules(&m), []);
    assert!(
        m.text
            .contains("Rule \"few\" for a Purchase:\n  the count   is at most 90.\n")
            || m.text
                .contains("Rule \"few\" for a Purchase:\n  the count is at most 90.\n"),
        "{}",
        m.text
    );
    assert!(
        m.notes
            .iter()
            .any(|n| n.starts_with("Order is renamed to Purchase")),
        "{:?}",
        m.notes
    );
}

#[test]
fn two_names_for_one_element_are_asked() {
    let m = both(
        &ORDER.replace("quantity", "count"),
        &ORDER.replace("quantity", "amount"),
    );
    assert_eq!(rules(&m), [("M.Property", "Order.quantity", Some("name"))]);
}

#[test]
fn two_orders_are_asked_and_one_is_kept() {
    let three = ORDER.replace("Open, Closed", "Open, Paid, Closed");
    let a = three.replace("Open, Paid, Closed", "Paid, Open, Closed");
    let b = three.replace("Open, Paid, Closed", "Closed, Open, Paid");
    laws(&three, &a, &b, &[], "orders");
    assert_eq!(
        rules(&ok(&three, &a, &b, &[])),
        [("M.Order", "Status", Some("literals"))]
    );
    assert_eq!(ok(&three, &a, &three, &[]).text, a);
}

#[test]
fn a_range_changed_under_a_new_rule_that_reads_it_is_pointed_out() {
    let ruled = format!("{ORDER}\nRule \"few\" for an Order:\n  the quantity is at most 90.\n");
    let m = both(&edit("to 99,", "to 500,"), &ruled);
    assert_eq!(rules(&m), []);
    let [s] = m.surprising.as_slice() else {
        panic!("{:#?}", m.surprising)
    };
    assert_eq!(
        (s.rule.as_str(), s.element.as_str()),
        ("M.Surprising", "Order.quantity")
    );
    assert_eq!(s.dependents, ["Order.few"]);
}

#[test]
fn a_model_of_some_of_the_changes_can_be_asked_for() {
    let m = both(
        &edit("to 99,", "to 500,"),
        &edit("Open, Closed", "Open, Paid, Closed"),
    );
    assert_eq!(m.changes.len(), 2);
    let base = tuml::parse(ORDER).unwrap();
    assert_eq!(
        print(&m.model_with(&[]).unwrap()).unwrap(),
        print(&base).unwrap()
    );
    let some = print(&m.model_with(&[0]).unwrap()).unwrap();
    assert!(some.contains("500") != some.contains("Paid"), "{some}");
    assert_eq!(
        print(&m.model_with(&[0, 1]).unwrap()).unwrap(),
        print(&m.model).unwrap()
    );
}

#[test]
fn a_decision_ends_a_conflict() {
    let take = |o: &str, t: &str, element: &str, take: Take| {
        let takes = [(element.to_string(), take)].into();
        merge_taking(ORDER, o, t, &[], &takes)
    };
    let (o, t) = (edit("1 to 99,", "5 to 500,"), edit("1 to 99,", "2 to 50,"));
    for (side, range) in [
        (Take::Ours, "5 to 500,"),
        (Take::Theirs, "2 to 50,"),
        (Take::Wider, "2 to 500,"),
    ] {
        let m = take(&o, &t, "Order.quantity", side).unwrap();
        assert_eq!(rules(&m), []);
        assert!(m.text.contains(range), "{side:?}: {}", m.text);
    }
    assert!(
        take(&o, &t, "Order.note", Take::Ours).is_err(),
        "nothing to decide"
    );

    let gone = edit("  - note: text of at most 200 characters\n", "");
    let used = format!("{ORDER}\nRule \"noted\" for an Order:\n  the note is not equal to \"\".\n");
    let kept = take(&gone, &used, "Order.note", Take::Theirs).unwrap();
    assert!(
        kept.text.contains("- note") && kept.text.contains("noted"),
        "{}",
        kept.text
    );
    let left = take(&gone, &used, "Order.note", Take::Ours).unwrap();
    assert_eq!(rules(&left), []);
    assert!(!left.text.contains("note"), "{}", left.text);

    let (a, b) = (
        ORDER.replace("quantity", "count"),
        ORDER.replace("quantity", "amount"),
    );
    let m = take(&a, &b, "Order.quantity", Take::Theirs).unwrap();
    assert_eq!(rules(&m), []);
    assert!(
        m.text.contains("- amount") && !m.text.contains("count"),
        "{}",
        m.text
    );

    let street = format!("{ORDER}\nAn Address has:\n  - street: text\n");
    let city = format!("{ORDER}\nAn Address has:\n  - city: text\n");
    let m = take(&street, &city, "Address", Take::Ours).unwrap();
    assert!(
        m.text.contains("street") && !m.text.contains("city"),
        "{}",
        m.text
    );
}
