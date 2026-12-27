//! Patches: every operation, and an error message for every way a patch can be wrong.

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn shop() -> String {
    read("model/domain/shop.tuml")
}

/// Apply a patch to the shop model and print the result canonically.
fn apply(patch: &str) -> String {
    let model = tuml::apply(&shop(), patch).unwrap_or_else(|e| panic!("{e}"));
    tuml::print(&model).unwrap()
}

fn error(patch: &str) -> String {
    match tuml::apply(&shop(), patch) {
        Ok(_) => panic!("patch was accepted:\n{patch}"),
        Err(e) => e.to_string(),
    }
}

const HEAD: &str = "Patch for Shop, version 1.\n\n";

#[test]
fn example_patch_gives_the_expected_model() {
    let out = apply(&read("model/patches/shop-refunds.tpatch"));
    assert_eq!(out, read("model/fixtures/shop-refunds.tuml"));
}

#[test]
fn patch_must_target_the_model_and_its_version() {
    assert_eq!(
        error("Patch for Store, version 1.\n\nRemove Customer.\n"),
        "patch line 1, column 11: this patch is for model Store, but the model is Shop"
    );
    assert_eq!(
        error("Patch for Shop, version 2.\n\nRemove Customer.\n"),
        "patch line 1, column 11: this patch is for version 2 of Shop, but the model is at version 1"
    );
}

#[test]
fn syntax_errors_point_into_the_patch() {
    assert_eq!(
        error(&format!("{HEAD}Delete Customer.\n")),
        "patch line 3, column 1: expected \"Add:\", \"Replace:\", \"Change:\", \"Use\", \"Move\", \"Written\" or \"Remove\", found \"Delete\""
    );
}

#[test]
fn add_merges_into_existing_elements() {
    let out = apply(&format!(
        "{HEAD}Add:\n  A Currency is one of: GBP.\n  A Customer has:\n    - phone: text\n"
    ));
    assert!(
        out.contains("A Currency is one of: EUR, USD, GBP."),
        "{out}"
    );
    assert!(out.contains("  - phone: text\n"), "{out}");
}

#[test]
fn add_refuses_duplicates_and_points_to_replace() {
    assert_eq!(
        error(&format!(
            "{HEAD}Add:\n  An Order has:\n    - total: integer\n"
        )),
        "patch line 5, column 7: Order already has \"total\"; use \"Replace:\" to change it"
    );
    assert_eq!(
        error(&format!(
            "{HEAD}Add:\n  Rule \"non negative total\" for an Order:\n    the total is at least 1.\n"
        )),
        "patch line 4, column 8: rule \"non negative total\" already exists for Order; use \"Replace:\" to change it"
    );
    assert_eq!(
        error(&format!(
            "{HEAD}Add:\n  Association Places:\n    - buyer: Customer\n    - purchase: Order\n"
        )),
        "patch line 4, column 15: Places already exists as an association; use \"Replace:\" or choose another name"
    );
}

#[test]
fn add_transitions_without_a_states_line() {
    let out = apply(&format!(
        "{HEAD}Add:\n  State machine Lifecycle for an Order:\n    - on reopen, Cancelled becomes Draft\n"
    ));
    assert!(
        out.contains("  - on reopen, Cancelled becomes Draft\n"),
        "{out}"
    );
}

#[test]
fn a_new_state_machine_needs_states() {
    let patch =
        format!("{HEAD}Add:\n  State machine Life for a Customer:\n    - on go, A becomes B\n");
    assert_eq!(
        error(&patch),
        "patch line 4, column 17: Customer has no state machine yet: a new state machine needs a \"- states:\" line"
    );
}

#[test]
fn replace_changes_a_rule_in_place() {
    let out = apply(&format!(
        "{HEAD}Replace:\n  Rule \"non negative total\" for an Order:\n    the total is at least 1.\n"
    ));
    assert!(
        out.contains("Rule \"non negative total\" for an Order:\n  the total is at least 1.\n")
    );
    assert!(!out.contains("at least 0"));
}

#[test]
fn replace_needs_something_to_replace() {
    assert_eq!(
        error(&format!(
            "{HEAD}Replace:\n  Rule \"positive total\" for an Order:\n    the total is at least 1.\n"
        )),
        "patch line 4, column 8: there is no rule \"positive total\" for Order to replace; use \"Add:\""
    );
}

#[test]
fn remove_lists_what_exists_when_the_target_is_missing() {
    assert_eq!(
        error(&format!("{HEAD}Remove from an Order:\n  - itemcount\n")),
        "patch line 4, column 5: Order has no attribute \"itemcount\"; its attributes are: total, item count, paid amount, currency"
    );
    assert_eq!(
        error(&format!(
            "{HEAD}Remove from state machine Lifecycle for an Order:\n  - on cancel, Paid becomes Cancelled\n"
        )),
        "patch line 4, column 5: Lifecycle has no transition \"on cancel, Paid becomes Cancelled\"; its transitions are: \"on place, Draft becomes Placed\", \"on pay, Placed becomes Paid\", \"on deliver, Paid becomes Delivered\", \"on cancel, Draft becomes Cancelled\", \"on cancel, Placed becomes Cancelled\""
    );
    assert_eq!(
        error(&format!("{HEAD}Remove Client.\n")),
        "patch line 3, column 8: there is no class, enumeration or association Client; there are: Currency, Customer, Order, Places"
    );
}

#[test]
fn removing_a_state_removes_its_transitions() {
    let out = apply(&format!(
        "{HEAD}Remove from state machine Lifecycle for an Order:\n  - state Cancelled\n"
    ));
    assert!(!out.contains("Cancelled"), "{out}");
}

#[test]
fn removing_a_class_removes_its_rules_and_state_machine() {
    let patch = format!(
        "{HEAD}Remove Places.\nRemove Order.\n\nRemove from a Customer:\n  - Rule \"within order limit\"\n  - Rule \"within total credit\"\n"
    );
    let out = apply(&patch);
    assert!(!out.contains("Order") && !out.contains("Rule") && !out.contains("State machine"));
}

#[test]
fn removing_a_referenced_attribute_reports_the_reference_in_the_model() {
    // The rule in the model still uses the total: the error points into the model.
    let e = error(&format!("{HEAD}Remove from an Order:\n  - total\n"));
    assert!(e.starts_with("line "), "{e}");
    assert!(e.contains("Order has no attribute \"total\""), "{e}");
}

#[test]
fn enumeration_values_can_be_removed() {
    let out = apply(&format!("{HEAD}Remove from a Currency:\n  - USD\n"));
    assert!(out.contains("A Currency is one of: EUR."), "{out}");
}

#[test]
fn removed_rules_and_state_machines() {
    let out = apply(&format!(
        "{HEAD}Remove from an Order:\n  - Rule \"non negative total\"\n  - Rule \"within credit\"\n  - State machine Lifecycle\n\nRemove from a Customer:\n  - Rule \"within order limit\"\n  - Rule \"within total credit\"\n"
    ));
    assert!(
        !out.contains("Rule") && !out.contains("State machine"),
        "{out}"
    );
}

#[test]
fn queries_are_added_replaced_and_removed() {
    let added = apply(&format!(
        "{HEAD}Add:\n  Query paid orders:\n    each Order such that the paid amount is greater than 0.\n  > The orders with a payment.\n"
    ));
    assert!(
        added.contains("Query paid orders:\n  each Order such that the paid amount is greater than 0.\n> The orders with a payment."),
        "{added}"
    );
    let replaced = apply(&format!(
        "{HEAD}Replace:\n  Query large orders with minimum (decimal):\n    each Order such that the total is greater than the minimum.\n"
    ));
    assert!(
        replaced.contains("each Order such that the total is greater than the minimum."),
        "{replaced}"
    );
    let removed = apply(&format!("{HEAD}Remove query large orders.\n"));
    assert!(!removed.contains("Query large orders"), "{removed}");
    assert!(removed.contains("Query currencies in use"), "{removed}");
    assert!(
        error(&format!("{HEAD}Remove query small orders.\n")).contains("small orders"),
        "a missing query is named"
    );
    assert!(
        error(&format!(
            "{HEAD}Add:\n  Query currencies in use:\n    each Order.\n"
        ))
        .contains("currencies in use"),
        "an existing query is not added twice"
    );
}
