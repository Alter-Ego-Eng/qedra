//! Review projections: committed pages are up to date (determinism), diffs
//! are element by element, and model text cannot break Markdown or Mermaid.

use std::path::Path;

use qed_model::ir::Model;
use qed_model::tuml;
use tuml_review::{ChangeKind, diff, document, mermaid, page, review};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn model(path: &str) -> Model {
    tuml::workspace::parse_file(&root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn committed(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap()
}

#[test]
fn committed_pages_are_up_to_date() {
    for (source, page) in [
        ("model/domain/shop.tuml", "model/review/shop.md"),
        ("model/self/qed.tuml", "model/review/qed.md"),
        ("model/self/expressions.tuml", "model/review/expressions.md"),
        ("model/self/types.tuml", "model/review/types.md"),
        ("model/self/machines.tuml", "model/review/machines.md"),
        ("model/self/instances.tuml", "model/review/instances.md"),
        ("model/fixtures/described.tuml", "model/review/described.md"),
        ("model/fixtures/infusion.tuml", "model/review/infusion.md"),
        ("model/kinds/kinds.tuml", "docs/reference/kinds-of-text.md"),
    ] {
        assert_eq!(
            format!("{}\n", document(&model(source)).unwrap()),
            committed(page),
            "{page} is stale: run `qed render {source} > {page}`"
        );
    }
    let page = review(
        &model("model/domain/shop.tuml"),
        &model("model/fixtures/shop-refunds.tuml"),
    )
    .unwrap();
    assert_eq!(
        format!("{page}\n"),
        committed("model/review/shop-refunds.md"),
        "model/review/shop-refunds.md is stale: run `qed diff`"
    );
}

#[test]
fn the_refunds_patch_is_four_additions_and_one_removal() {
    let changes = diff(
        &model("model/domain/shop.tuml"),
        &model("model/fixtures/shop-refunds.tuml"),
    )
    .unwrap();
    let summary: Vec<(ChangeKind, &str)> = changes
        .iter()
        .map(|c| (c.kind, c.element().id.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (ChangeKind::Added, "Order.refundedAmount"),
            (ChangeKind::Added, "Order.refundWithinPayment"),
            (ChangeKind::Added, "Order.Lifecycle.Refunded"),
            (
                ChangeKind::Added,
                "Order.Lifecycle[Paid->Refunded on refund]"
            ),
            (
                ChangeKind::Removed,
                "Order.Lifecycle[Placed->Cancelled on cancel]"
            ),
        ]
    );
}

#[test]
fn a_new_description_is_a_change_of_its_element() {
    let old = tuml::parse("Model M, version 1.\n\nAn Order has:\n  - total: decimal\n").unwrap();
    let new = tuml::parse(
        "Model M, version 1.\n\nAn Order has:\n  - total: decimal\n    > Taxes included.\n",
    )
    .unwrap();
    let changes = diff(&old, &new).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Changed);
    assert_eq!(changes[0].element().id, "Order.total");
    let page = review(&old, &new).unwrap();
    assert!(
        page.contains(
            "  An Order has:\n-   - total: decimal\n+   - total: decimal\n+     > Taxes included.\n"
        ),
        "{page}"
    );
}

#[test]
fn identical_models_have_no_changes() {
    let m = model("model/domain/shop.tuml");
    assert!(diff(&m, &m).unwrap().is_empty());
    assert!(review(&m, &m).unwrap().ends_with("No changes.\n"));
}

#[test]
fn a_removed_class_is_red_before_and_absent_after() {
    let old = tuml::parse(
        "Model M, version 1.\n\nAn Order has:\n  - total: decimal\n\nA Note has:\n  - text: text\n",
    )
    .unwrap();
    let new = tuml::parse("Model M, version 1.\n\nAn Order has:\n  - total: decimal\n").unwrap();
    let page = review(&old, &new).unwrap();
    let (merged, rest) = page.split_once("<details>").unwrap();
    assert!(merged.contains("- 🟥 remove the class Note"), "{page}");
    assert!(merged.contains("  style Note fill:#fce8e6"), "{page}");
    let (before, after) = rest.split_once("### After").unwrap();
    assert!(before.contains("  style Note fill:#fce8e6"), "{page}");
    assert!(!after.contains("Note"), "{page}");
}

#[test]
fn mermaid_text_cannot_break_out_of_a_label() {
    assert_eq!(
        mermaid::text("a \"b\"; c <d> #1 %% {e} `f`\nnext"),
        "a #quot;b#quot;#59; c #lt;d#gt; #35;1 #37;#37; #123;e#125; #96;f#96; next"
    );
}

#[test]
fn model_text_is_escaped_in_markdown() {
    assert_eq!(
        page::md("\"<b>\" *x* _y_ `z`"),
        "\"\\<b\\>\" \\*x\\* \\_y\\_ \\`z\\`"
    );
}

#[test]
fn description_headings_nest_under_the_page_headings() {
    let page = document(&model("model/fixtures/described.tuml")).unwrap();
    assert!(page.contains("\n### Scope\n"), "{page}");
    assert!(!page.contains("\n## Scope\n"), "{page}");
}

#[test]
fn committed_platform_pages_are_up_to_date() {
    for (source, profile, page) in [
        (
            "model/domain/shop.tuml",
            "local",
            "model/review/shop.local.md",
        ),
        (
            "model/domain/shop.tuml",
            "cloud",
            "model/review/shop.cloud.md",
        ),
        (
            "model/fixtures/described.tuml",
            "cloud",
            "model/review/described.cloud.md",
        ),
    ] {
        let p = qed_mda::Profile::parse(&committed(&format!("profiles/{profile}.toml"))).unwrap();
        let platform = qed_mda::lower(&model(source), &p).unwrap();
        assert_eq!(
            format!("{}\n", tuml_review::platform(&platform)),
            committed(page),
            "{page} is stale: run `qed lower {source} --profile {profile} --format markdown > {page}`"
        );
    }
}

#[test]
fn the_merged_state_diagram_keeps_removed_transitions_marked() {
    let page = review(
        &model("model/domain/shop.tuml"),
        &model("model/fixtures/shop-refunds.tuml"),
    )
    .unwrap();
    let merged = page
        .split("## State machine Lifecycle of Order")
        .nth(1)
        .and_then(|s| s.split("<details>").next())
        .unwrap();
    assert!(
        merged.contains("S_Placed --> S_Cancelled : − cancel"),
        "{merged}"
    );
    assert!(
        merged.contains("S_Paid --> S_Refunded : + refund"),
        "{merged}"
    );
    assert!(merged.contains("class S_Refunded added"), "{merged}");
}

#[test]
fn a_changed_value_of_an_instance_is_one_sentence() {
    let before = "Model Yard, version 1.\n\nA Plot has:\n  - area: integer from 0 to 1000\n\nThe Plot Corner has:\n  - area: 300\n";
    let after = before.replace("area: 300", "area: 320");
    let changes =
        tuml_review::change_set(&tuml::parse(before).unwrap(), &tuml::parse(&after).unwrap())
            .unwrap();
    let sentences: Vec<&str> = changes.iter().map(|c| c.sentence.as_str()).collect();
    assert_eq!(
        sentences,
        ["change the value area of Corner: \"300\" becomes \"320\""]
    );
}

/// States inside another one are drawn in its frame, with what it does when
/// it is entered and left beside it (step 42a); putting states inside one
/// that held none, or moving a state, is a hazard.
#[test]
fn states_inside_others_are_drawn_and_their_hazards_said() {
    let before = tuml::parse("Model M, version 1.\n\nA Lamp has:\n  - warm: boolean, initially false\n\nState machine Light for a Lamp:\n  - states: Off (initial), On, Dim\n  - on press, Off becomes On\n  - on dim, On becomes Dim\n  - on press, On becomes Off\n").unwrap();
    let after = tuml::parse("Model M, version 1.\n\nA Lamp has:\n  - warm: boolean, initially false\n\nState machine Light for a Lamp:\n  - states: Off (initial), On\n  - inside On: Bright (initial), Dim\n  - entering On, set the warm to true\n  - on press, Off becomes On\n  - on dim, On stays and moves to Dim\n  - on press, On becomes Off\n").unwrap();
    let c = &after.classes[0];
    let sm = c.statemachine.as_ref().unwrap();
    let drawn = mermaid::state_diagram(c, sm, &mermaid::Marks::new()).unwrap();
    for part in [
        "  state S_On {\n    state \"Bright\" as S_Bright\n    state \"Dim\" as S_Dim\n    [*] --> S_Bright\n  }\n",
        "note right of S_On\n    entering, set the warm to true\n",
        "S_On --> S_Dim : dim (stays)",
    ] {
        assert!(drawn.contains(part), "{part}\n{drawn}");
    }
    let page = review(&before, &after).unwrap();
    for part in [
        "puts states inside On of Lamp: stored objects in On need to be in one of them",
        "moves the state Dim of Lamp from the machine itself to On",
        "changes what entering On does",
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
}
