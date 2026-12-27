//! What a patch was written against (step 61a): tools write it, it changes
//! nothing, and what has changed since is found.

use tuml::merging::relied;
use tuml::tuml::original::{as_read, changed_since, is_recorded};

fn with_original(base: &str, patch: &str) -> Result<String, tuml::tuml::Error> {
    let relied = relied(base, patch, &[]);
    tuml::tuml::original::with_original(base, patch, &relied)
}

const SHOP: &str = "Model Shop, version 1.

A Line has:
> One line of an order.
  - quantity: integer from 1 to 99, initially 1
  - note: text of at most 200 characters

Rule \"some\" for a Line:
  the quantity is at least 1.
";

const NOTES: &str = "Patch for Shop, version 1.

Replace:
  A Line has:
  > One line of an order.
    - quantity: integer from 1 to 99, initially 1
    - note: text of at most 900 characters
";

fn raised() -> String {
    SHOP.replace("to 99,", "to 500,")
}

#[test]
fn the_record_changes_nothing_and_is_written_once() {
    let recorded = with_original(SHOP, NOTES).unwrap();
    assert!(is_recorded(&recorded) && !is_recorded(NOTES));
    assert!(recorded.starts_with(NOTES), "{recorded}");
    assert!(
        recorded.contains("\nWritten against:\n  A Line has:\n  > One line"),
        "{recorded}"
    );
    assert!(!recorded.contains("Rule \"some\""), "only what it names");
    assert_eq!(
        tuml::apply(SHOP, &recorded).unwrap(),
        tuml::apply(SHOP, NOTES).unwrap()
    );
    assert_eq!(with_original(&raised(), &recorded).unwrap(), recorded);
    assert_eq!(as_read(SHOP, NOTES).unwrap(), None);
}

#[test]
fn a_change_made_since_is_found() {
    let recorded = with_original(SHOP, NOTES).unwrap();
    assert!(changed_since(SHOP, &recorded).unwrap().is_empty());
    let since = changed_since(&raised(), &recorded).unwrap();
    let [s] = since.as_slice() else {
        panic!("{since:?}")
    };
    assert_eq!(
        (s.element.as_str(), s.what.as_str()),
        ("Line", "the class Line")
    );
    assert!(s.base.as_ref().unwrap().contains("to 99,"));
    assert!(s.theirs.as_ref().unwrap().contains("to 500,"));
    assert!(s.yours.as_ref().unwrap().contains("900"));
    assert_eq!(as_read(&raised(), &recorded).unwrap().unwrap(), SHOP);
}

#[test]
fn another_layout_and_a_change_elsewhere_are_no_change() {
    let recorded = with_original(SHOP, NOTES).unwrap();
    let laid_out = SHOP
        .replace("  - note:", "\n  -   note:")
        .replace("at least 1.", "at least 2.");
    assert!(changed_since(&laid_out, &recorded).unwrap().is_empty());
}

#[test]
fn an_element_removed_or_made_since_is_found() {
    let recorded = with_original(SHOP, NOTES).unwrap();
    let gone = "Model Shop, version 1.\n\nA Basket has:\n  - weight: integer\n";
    let since = changed_since(gone, &recorded).unwrap();
    assert!(matches!(since.as_slice(), [s] if s.base.is_some() && s.theirs.is_none()));

    let new = "Patch for Shop, version 1.\n\nAdd:\n  An Address has:\n    - street: text\n";
    let recorded = with_original(SHOP, new).unwrap();
    assert!(
        recorded.ends_with("Written against nothing it names.\n"),
        "{recorded}"
    );
    assert!(changed_since(SHOP, &recorded).unwrap().is_empty());
    let there = format!("{SHOP}\nAn Address has:\n  - city: text\n");
    let since = changed_since(&there, &recorded).unwrap();
    assert!(matches!(since.as_slice(), [s] if s.base.is_none() && s.theirs.is_some()));
}

#[test]
fn removing_a_class_names_what_goes_with_it() {
    let remove = "Patch for Shop, version 1.\n\nRemove Line.\n";
    let recorded = with_original(SHOP, remove).unwrap();
    assert!(recorded.contains("Rule \"some\" for a Line:"), "{recorded}");
    let ruled = SHOP.replace("at least 1.", "at least 2.");
    let since = changed_since(&ruled, &recorded).unwrap();
    assert!(
        matches!(since.as_slice(), [s] if s.element == "Line.some"),
        "{since:?}"
    );
}

/// A patch that adds a rule relies on what the rule reads: if that has
/// changed since, it is said, though the patch does not touch it.
#[test]
fn what_a_patch_relies_on_is_recorded() {
    let rule = "Patch for Shop, version 1.\n\nAdd:\n  Rule \"few\" for a Line:\n    the quantity is at most 90.\n";
    let recorded = with_original(SHOP, rule).unwrap();
    assert!(
        recorded.contains("Written against:\n  A Line has:"),
        "{recorded}"
    );
    assert!(changed_since(SHOP, &recorded).unwrap().is_empty());
    let since = changed_since(&raised(), &recorded).unwrap();
    assert!(
        matches!(since.as_slice(), [s] if s.relied && s.element == "Line"),
        "{since:?}"
    );
}
