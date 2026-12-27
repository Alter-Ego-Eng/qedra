//! `Change:` sets values of instances that exist and keeps the others;
//! `Remove from NAME:` removes values (roadmap step 49, for ink).

const MODEL: &str = "Model Yard, version 1.

A Plot has:
  - name: text
  - area: integer from 0 to 1000
  - neighbours: list of text

The Plot Corner has:
  - name: \"Corner\"
  - area: 300
";

const HEAD: &str = "Patch for Yard, version 1.\n\n";

fn apply(patch: &str) -> String {
    let model = tuml::apply(MODEL, &format!("{HEAD}{patch}")).unwrap_or_else(|e| panic!("{e}"));
    tuml::print(&model).unwrap()
}

fn error(patch: &str) -> String {
    match tuml::apply(MODEL, &format!("{HEAD}{patch}")) {
        Ok(_) => panic!("patch was accepted:\n{patch}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_changed_value_replaces_the_one_written_and_keeps_the_others() {
    let out = apply("Change:\n  The Plot Corner has:\n    - area: 320\n");
    assert!(
        out.contains("  - name: \"Corner\"\n  - area: 320\n"),
        "{out}"
    );
}

#[test]
fn a_value_not_yet_written_is_added() {
    let out = apply("Change:\n  The Plot Corner has:\n    - neighbours: \"North\" and \"East\"\n");
    assert!(
        out.contains("  - area: 300\n  - neighbours: \"North\" and \"East\"\n"),
        "{out}"
    );
}

#[test]
fn a_description_given_replaces_the_one_written() {
    let out =
        apply("Change:\n  The Plot Corner has:\n  > The plot at the corner.\n    - area: 1\n");
    assert!(
        out.contains("The Plot Corner has:\n> The plot at the corner.\n"),
        "{out}"
    );
}

#[test]
fn values_are_removed_by_name() {
    let out = apply("Remove from Corner:\n  - area\n");
    assert!(
        out.contains("  - name: \"Corner\"\n\n") || out.ends_with("  - name: \"Corner\"\n"),
        "{out}"
    );
    assert!(!out.contains("area: 300"), "{out}");
}

#[test]
fn changing_what_is_not_there_is_refused() {
    assert_eq!(
        error("Change:\n  The Plot Garden has:\n    - area: 1\n"),
        "patch line 4, column 12: there is no instance Garden; use \"Add:\" to write a new one"
    );
    assert_eq!(
        error("Remove from Corner:\n  - neighbours\n"),
        "patch line 4, column 5: Corner has no neighbours written"
    );
    assert_eq!(
        error("Remove from Garden:\n  - area\n"),
        "patch line 3, column 13: there is no instance Garden; use \"Add:\" to write a new one"
    );
}

#[test]
fn change_is_for_instances_only() {
    assert_eq!(
        error("Change:\n  A Plot has:\n    - depth: integer\n"),
        "patch line 3, column 1: \"Change:\" sets values of instances; use \"Replace:\" for other elements"
    );
}

/// A list may hold a value more than once, the last one too.
#[test]
fn a_repeated_value_of_a_list_is_printed() {
    let text = "Model M, version 1.\n\nA Case has:\n  - events: list of text\n\nThe Case One has:\n  - events: \"start\", \"go\" and \"go\"\n";
    let m = tuml::parse(text).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), text);
}
