//! Values of the transformation language added for the lowering (step 34):
//! texts and lists joined (`followed by`), the naming conventions, values
//! chosen by conditions, and derived attributes that call themselves, with
//! a cycle stopped by the depth limit.

use qed_model::tuml;

const SOURCE: &str = "Model Shapes, version 1.

A Shapes has:
  - kinds: list of Kind

A Kind has:
  - id: text
  - name: text
  - parent: optional text
  - size: integer
";

const TARGET: &str = "Model Names, version 1.

A Names has:
  - entries: list of Entry

An Entry has:
  - path: text
  - table: text
  - chain: list of text
  - label: text
  - big: boolean
";

const TRANSFORMATION: &str = "Transformation Naming, version 1, from Shapes to Names.

The chain of a Kind are (the chain of the Kind identified by the parent of the kind followed by the kind if the kind has a parent, otherwise the kind).
> The kind's ancestors, the root first, then the kind.

Make a Names from a Shapes:
  - entries: an Entry from each kind of the kinds of the shapes

Make an Entry from a Kind:
  - path: \"/api/\" followed by the kebab case of the plural of the snake case of the name of the kind
  - table: the snake case of the name of the kind
  - chain: the name of the chain of the kind
  - label: (\"large\" if the size of the kind is greater than 10, \"medium\" if the size of the kind is greater than 5, otherwise \"small\") followed by \" \" followed by the size of the kind
  - big: whether (the size of the kind if the kind has a parent, otherwise 0) is greater than 5
";

fn run(input: serde_json::Value) -> Result<serde_json::Value, String> {
    let t = tuml::transformation::parse(TRANSFORMATION).unwrap_or_else(|e| panic!("{e:?}"));
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    qed_transform::run(&t, &[&source], &target, &[input])
}

fn kind(id: &str, name: &str, parent: Option<&str>, size: i64) -> serde_json::Value {
    serde_json::json!({"id": id, "name": name, "parent": parent, "size": size})
}

#[test]
fn joins_names_cases_and_recursion() {
    let out = run(serde_json::json!({"kinds": [
        kind("Item", "Item", None, 3),
        kind("OrderLine", "OrderLine", Some("Item"), 7),
        kind("Category", "Category", Some("OrderLine"), 12),
    ]}))
    .unwrap();
    let entries = out["entries"].as_array().unwrap();
    let field = |i: usize, f: &str| entries[i][f].clone();
    assert_eq!(field(0, "path"), "/api/items");
    assert_eq!(field(1, "path"), "/api/order-lines");
    assert_eq!(field(2, "path"), "/api/categories");
    assert_eq!(field(1, "table"), "order_line");
    assert_eq!(
        field(2, "chain"),
        serde_json::json!(["Item", "OrderLine", "Category"])
    );
    assert_eq!(field(0, "chain"), serde_json::json!(["Item"]));
    assert_eq!(field(0, "label"), "small 3");
    assert_eq!(field(1, "label"), "medium 7");
    assert_eq!(field(2, "label"), "large 12");
    // A conditional value inside a comparison, not a group of conditions.
    assert_eq!(field(0, "big"), false);
    assert_eq!(field(1, "big"), true);
}

#[test]
fn a_cycle_stops_at_the_depth_limit() {
    let err = run(serde_json::json!({"kinds": [
        kind("A", "A", Some("B"), 1),
        kind("B", "B", Some("A"), 1),
    ]}))
    .unwrap_err();
    assert!(
        err.contains("the chain of") && err.contains("a cycle?"),
        "{err}"
    );
}

#[test]
fn the_new_values_print_as_written() {
    let t = tuml::transformation::parse(TRANSFORMATION).unwrap();
    let printed = tuml::transformation::print(&t);
    assert_eq!(printed, TRANSFORMATION);
}

const SETTINGS: &str = "Model Settings, version 1.

A Settings has:
  - prefix: text
  - managed: boolean
";

const CATALOG: &str = "Model Catalog, version 1.

A Catalog has:
  - links: list of Link
  - secrets: list of Secret
  - prefix: text

A Link has:
  - path: text
  - pair: text

A Secret has:
  - name: text
";

const LABELLED: &str = "Transformation Catalog, version 1, from Shapes and Settings to Catalog.

Make a Catalog from a Shapes and a Settings:
  - links: a Link from each kind of the kinds of the shapes sorted by the name of the kind, and the settings
  - secrets: each secret of (a Secret, the url, from the settings followed by (a Secret, the password, from the settings if the managed of the settings is equal to false, otherwise nothing) followed by a Secret, the token, from the settings) sorted by the name of the secret
  - prefix: the prefix of the settings

Make a Link from a Kind and a Settings:
  - path: the prefix of the settings followed by the kebab case of the name of the kind
  - pair: the text of a Pair from the kind, and the kind

Make a Pair from a Kind (the child) and a Kind (the parent):
  - text: the name of the child followed by \" of \" followed by the name of the parent

Make a Secret, the url, from a Settings:
  - name: \"database-url\"

Make a Secret, the password, from a Settings:
  - name: \"database-password\"

Make a Secret, the token, from a Settings:
  - name: \"api-token\"
";

fn labelled(managed: bool) -> serde_json::Value {
    let t = tuml::transformation::parse(LABELLED).unwrap_or_else(|e| panic!("{e:?}"));
    let source = tuml::parse(SOURCE).unwrap();
    let settings = tuml::parse(SETTINGS).unwrap();
    let target = tuml::parse(&format!("{CATALOG}\nA Pair has:\n  - text: text\n")).unwrap();
    qed_transform::run(
        &t,
        &[&source, &settings],
        &target,
        &[
            serde_json::json!({"kinds": [
                kind("Zone", "Zone", None, 1),
                kind("ItemKind", "ItemKind", None, 1),
            ]}),
            serde_json::json!({"prefix": "/api/", "managed": managed}),
        ],
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn labels_names_of_sources_inputs_and_order() {
    let out = labelled(false);
    assert_eq!(out["prefix"], "/api/");
    let links = out["links"].as_array().unwrap();
    // Sorted by name: ItemKind before Zone.
    assert_eq!(links[0]["path"], "/api/item-kind");
    assert_eq!(links[1]["path"], "/api/zone");
    assert_eq!(links[0]["pair"], "ItemKind of ItemKind");
    let names: Vec<&str> = out["secrets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["api-token", "database-password", "database-url"]);
    let managed = labelled(true);
    assert_eq!(managed["secrets"].as_array().unwrap().len(), 2);
}

#[test]
fn labelled_mappings_print_as_written() {
    let t = tuml::transformation::parse(LABELLED).unwrap();
    assert_eq!(tuml::transformation::print(&t), LABELLED);
}

const SPELLED: &str = "Model Spelled, version 1.

A Spelled has:
  - constant: text
  - doc: text
  - includes: list of text
  - single: list of text
";

const SPELLING: &str = "Transformation Spelling, version 1, from Shapes to Spelled.

Make a Spelled from a Shapes:
  - constant: the constant case of the name of the first of the kinds of the shapes followed by \"_H\"
  - doc: \"First.\" followed by a blank line followed by \"Second.\" followed by a new line followed by \"Third.\"
  - includes: the texts \"<stdbool.h>\", \"<stddef.h>\" and \"<stdint.h>\"
  - single: the name of the first of the kinds of the shapes followed by \" *self\"
";

/// The constant case, line breaks, lists of texts and a single value as a
/// list of one (step 54d, slice 5),
/// read, run and printed back as they were written.
#[test]
fn constant_case_line_breaks_and_lists_of_texts() {
    let t = tuml::transformation::parse(SPELLING).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), SPELLING);
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(SPELLED).unwrap();
    let out = qed_transform::run(
        &t,
        &[&source],
        &target,
        &[serde_json::json!({"kinds": [kind("K.a", "flowRate", None, 1)]})],
    )
    .unwrap();
    assert_eq!(out["constant"], "FLOW_RATE_H");
    assert_eq!(out["doc"], "First.\n\nSecond.\nThird.");
    assert_eq!(
        out["includes"],
        serde_json::json!(["<stdbool.h>", "<stddef.h>", "<stdint.h>"])
    );
    // A single value where a list is made: a list of one.
    assert_eq!(out["single"], serde_json::json!(["flowRate *self"]));
}

/// A list chosen by a condition keeps its parentheses when more values
/// follow it: without them, the condition would read the next value as its
/// own (`such that the size of the kind is equal to 3 followed by …`).
#[test]
fn a_condition_does_not_run_on_after_printing() {
    let text = "Transformation Ranked, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: (an Entry from each kind of the kinds of the shapes such that the size of the kind is equal to 3) followed by an Entry from each kind of the kinds of the shapes such that the size of the kind is equal to 1
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
}

/// A value that ends with a `from` list is printed in parentheses before
/// a comma: only `, and` goes on with the list, and the grammar reads a
/// comma after an open list as the list's own.
#[test]
fn a_from_list_before_a_comma_is_closed() {
    let text = "Transformation Closed, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: for each entry of (the entries of an Entry from the shapes), an Entry from the entry, and the shapes
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let open = text.replace(
        "(the entries of an Entry from the shapes)",
        "the entries of an Entry from the shapes",
    );
    let t = tuml::transformation::parse(&open).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
}

const DOCUMENTED: &str = "Model Documented, version 1.

A Documented has:
  - doc: text
  - parameters: list of text
";

const DOCUMENTING: &str = "Transformation Documenting, version 1, from Shapes to Documented.

Make a Documented from a Shapes:
  - doc: \"The event `\" followed by the words of the name of the first of the kinds of the shapes followed by \"`:\" followed by a new line followed by \"one\" followed by a new line followed by \"two  \" indented by 2 followed by the concatenation of (for each kind of the kinds of the shapes, (\" \" followed by the size of the kind)) followed by the concatenation of nothing
  - parameters: \"shapes_t *\" followed by \"self\" followed by (for each kind of the kinds of the shapes, (\"int32_t \" followed by the snake case of the name of the kind)) followed by (\"int32_t\" followed by \" found\") followed by (\"int32_t\" followed by \" *count\")
";

/// The words of a name, a text indented line by line, the concatenation of
/// a list of texts, and texts among lists (step 54d, slice 5).
#[test]
fn words_indentation_concatenation_and_texts_among_lists() {
    let t = tuml::transformation::parse(DOCUMENTING).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), DOCUMENTING);
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(DOCUMENTED).unwrap();
    let out = qed_transform::run(
        &t,
        &[&source],
        &target,
        &[serde_json::json!({"kinds": [
            kind("K.a", "startInfusion", None, 3),
            kind("K.b", "newRate", None, 12),
        ]})],
    )
    .unwrap();
    assert_eq!(out["doc"], "The event `start infusion`:\none\n  two 3 12");
    assert_eq!(
        out["parameters"],
        serde_json::json!([
            "shapes_t *self",
            "int32_t start_infusion",
            "int32_t new_rate",
            "int32_t found",
            "int32_t *count"
        ])
    );
}

/// A backslash or a quote in a text is printed escaped, so the printed
/// transformation reads back the same (`"\\valid"` is ACSL's `\valid`).
#[test]
fn texts_with_backslashes_and_quotes_print_escaped() {
    let text = "Transformation Escaped, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: an Entry from each kind of the kinds of the shapes

Make an Entry from a Kind:
  - path: \"\\\\valid(\" followed by the name of the kind followed by \")\"
  - table: \"say \\\"hi\\\"\"
  - chain: nothing
  - label: \"\"
  - big: false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let out = run_with(
        &t,
        serde_json::json!({"kinds": [kind("K.a", "x", None, 1)]}),
    );
    assert_eq!(out["entries"][0]["path"], "\\valid(x)");
    assert_eq!(out["entries"][0]["table"], "say \"hi\"");
}

fn run_with(
    t: &qed_model::transformation::Transformation,
    input: serde_json::Value,
) -> serde_json::Value {
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    qed_transform::run(t, &[&source], &target, &[input]).unwrap()
}

/// `an Entry with path …, table … and big …`: an object of the target made
/// in place, its fields in its class's order; printed back the same.
#[test]
fn instances_make_objects_in_place() {
    let text = "Transformation Inline, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: (an Entry with path \"/\", table the name of the first of the kinds of the shapes, chain (\"a\" followed by \"b\"), label (the snake case of \"BigKind\" followed by \"!\") and big true) followed by (for each kind of the kinds of the shapes, an Entry with path \"/k\", table the name of the kind, chain nothing, label \"\" and big (whether the size of the kind is greater than 10))
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let out = run_with(
        &t,
        serde_json::json!({"kinds": [kind("K.a", "Pump", None, 12), kind("K.b", "Tank", None, 3)]}),
    );
    let e = out["entries"].as_array().unwrap();
    assert_eq!(e.len(), 3);
    assert_eq!(e[0]["table"], "Pump");
    assert_eq!(e[0]["chain"], serde_json::json!(["ab"]));
    assert_eq!(e[0]["label"], "big_kind!");
    assert_eq!(e[1]["big"], true);
    assert_eq!(e[2]["table"], "Tank");
    assert_eq!(e[2]["big"], false);
}

/// An instance gives every field of its class once, in its class's order,
/// and names a class of the target.
#[test]
fn instances_are_checked_before_running() {
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    for (entry, error) in [
        (
            "an Entry with table \"t\", path \"/\", chain nothing, label \"\" and big true",
            "give path, table, chain, label, big, in this order",
        ),
        (
            "an Entry with path \"/\", table \"t\", chain nothing and label \"\"",
            "give path, table, chain, label, big, in this order",
        ),
        ("a Shelf with path \"/\"", "defines no class Shelf"),
    ] {
        let text = format!(
            "Transformation Inline, version 1, from Shapes to Names.\n\nMake a Names from a Shapes:\n  - entries: {entry}\n"
        );
        let t = tuml::transformation::parse(&text).unwrap_or_else(|e| panic!("{e:?}"));
        let e = qed_transform::run(&t, &[&source], &target, &[serde_json::json!({"kinds": []})])
            .unwrap_err();
        assert!(e.contains(error), "{entry}: {e}");
    }
}

/// `there is a Kind within …` with no condition, and a run from the mapping
/// labelled `the small` instead of the first.
#[test]
fn class_tests_without_conditions_and_labelled_entries() {
    let text = "Transformation Entries, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: an Entry with path \"/\", table \"all\", chain nothing, label \"\" and big (whether there is a Kind within the kinds of the shapes)

Make a Names, the small, from a Shapes:
  - entries: an Entry with path \"/small\", table \"none\", chain nothing, label \"\" and big false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let input = serde_json::json!({"kinds": [kind("K.a", "Pump", None, 1)]});
    let first = qed_transform::run(&t, &[&source], &target, std::slice::from_ref(&input)).unwrap();
    assert_eq!(first["entries"][0]["big"], true);
    let empty =
        qed_transform::run(&t, &[&source], &target, &[serde_json::json!({"kinds": []})]).unwrap();
    assert_eq!(empty["entries"][0]["big"], false);
    let small = qed_transform::run_entry(
        &t,
        Some("small"),
        &[&source],
        &target,
        std::slice::from_ref(&input),
    )
    .unwrap();
    assert_eq!(small["entries"][0]["path"], "/small");
    let none = qed_transform::run_entry(&t, Some("large"), &[&source], &target, &[input]);
    assert!(
        none.unwrap_err()
            .contains("no mapping labelled \"the large\"")
    );
}

/// Two sources may each have a class of the same name: `there is a Kind
/// within …` finds objects of that class in their own metamodel.
#[test]
fn class_tests_read_each_object_in_its_own_model() {
    let tags = tuml::parse("Model Tags, version 1.\n\nA Tags has:\n  - kinds: list of Kind\n\nA Kind has:\n  - word: text\n").unwrap();
    let text = "Transformation Both, version 1, from Shapes and Tags to Names.

Make a Names from a Shapes:
  - entries: an Entry with path \"/\", table \"t\", chain nothing, label \"\" and big (whether there is a Kind within the kinds of the tags)
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let out = qed_transform::run(
        &t,
        &[&source, &tags],
        &target,
        &[
            serde_json::json!({"kinds": []}),
            serde_json::json!({"kinds": [{"word": "hot"}]}),
        ],
    )
    .unwrap();
    assert_eq!(out["entries"][0]["big"], true);
}

/// `the part of the kinds of the shapes before the kind`: the elements of a
/// list before one of them; and `the last of the kind`, of an object, is
/// its attribute `last` (here a derived one), not the end of a list.
#[test]
fn the_part_of_a_list_before_an_element_and_attributes_named_last() {
    let text = "Transformation Before, version 1, from Shapes to Names.

The last of a Kind is the name of the kind.

Make a Names from a Shapes:
  - entries: for each kind of the kinds of the shapes, an Entry from the kind, and the shapes

Make an Entry from a Kind and a Shapes:
  - path: \"/\"
  - table: the last of the kind
  - chain: the name of the part of the kinds of the shapes before the kind
  - label: \"\"
  - big: false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let out = run_with(
        &t,
        serde_json::json!({"kinds": [
            kind("K.a", "a", None, 1),
            kind("K.b", "b", None, 2),
            kind("K.c", "c", None, 3),
        ]}),
    );
    let chains: Vec<&serde_json::Value> = out["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["chain"])
        .collect();
    assert_eq!(
        chains,
        [
            &serde_json::json!([]),
            &serde_json::json!(["a"]),
            &serde_json::json!(["a", "b"])
        ]
    );
    assert_eq!(out["entries"][2]["table"], "c");

    // A value that is not in the list has no part before it.
    let wrong = text.replace(
        "of the shapes before the kind",
        "of the shapes before the shapes",
    );
    let t = tuml::transformation::parse(&wrong).unwrap();
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let e = qed_transform::run(
        &t,
        &[&source],
        &target,
        &[serde_json::json!({"kinds": [kind("K.a", "a", None, 1)]})],
    )
    .unwrap_err();
    assert!(e.contains("not in the list"), "{e}");
}

/// A derived attribute names the metamodel of its class when an earlier
/// source has a class of the same name (`of Sizes`): without it, the
/// attribute belongs to the first source's class.
#[test]
fn a_derived_attribute_of_a_class_of_a_later_source() {
    let sizes = tuml::parse(
        "Model Sizes, version 1.

A Sizes has:
  - kinds: list of Kind

A Kind has:
  - size: integer
",
    )
    .unwrap();
    let text = "Transformation Both, version 1, from Shapes and Sizes to Names.

The label of a Kind of Sizes is \"size \" followed by the size of the kind.

Make a Names from a Shapes and a Sizes:
  - entries: for each kind of the kinds of the sizes, an Entry from the kind

Make an Entry from a Kind of Sizes:
  - path: \"/\"
  - table: \"t\"
  - chain: nothing
  - label: the label of the kind
  - big: false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let source = tuml::parse(SOURCE).unwrap();
    let target = tuml::parse(TARGET).unwrap();
    let out = qed_transform::run(
        &t,
        &[&source, &sizes],
        &target,
        &[
            serde_json::json!({"kinds": [kind("K.a", "a", None, 1)]}),
            serde_json::json!({"kinds": [{"size": 7}]}),
        ],
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out["entries"][0]["label"], "size 7");
    // Without `of Sizes`, the attribute is the Shapes kind's, which a
    // kind of Sizes does not have.
    let plain = text.replace("a Kind of Sizes is", "a Kind is");
    let t = tuml::transformation::parse(&plain).unwrap();
    let err = qed_transform::run(
        &t,
        &[&source, &sizes],
        &target,
        &[
            serde_json::json!({"kinds": [kind("K.a", "a", None, 1)]}),
            serde_json::json!({"kinds": [{"size": 7}]}),
        ],
    )
    .unwrap_err();
    assert!(err.contains("has no \"label\""), "{err}");
}

/// A `there is … such that` inside `and` or `or` prints in parentheses
/// when its condition would otherwise take what follows it or join it with
/// the other word, and a condition of several parts after `such that` is in
/// parentheses too, so the printed text reads back the same.
#[test]
fn a_there_is_inside_and_or_prints_so_it_reads_back() {
    for condition in [
        "(there is a kind of the kinds of the shapes such that (the size of the kind is greater than 1 and the size of the kind is less than 9)) or 1 is equal to 2",
        "(there is a kind of the kinds of the shapes such that the size of the kind is greater than 1) and 1 is equal to 1",
        "1 is equal to 2 or (there is a kind of the kinds of the shapes such that (the size of the kind is greater than 1 and the size of the kind is less than 9))",
        "1 is equal to 1 and there is a kind of the kinds of the shapes such that (the size of the kind is greater than 1 and the size of the kind is less than 9)",
    ] {
        let text = format!(
            "Transformation Exists, version 1, from Shapes to Names.

The found of a Shapes is whether {condition}.

Make a Names from a Shapes:
  - entries: nothing
"
        );
        let t = tuml::transformation::parse(&text).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(tuml::transformation::print(&t), text);
    }
}

/// `for each kind of L and each other of M`: the elements at the same
/// position of two lists, both named, as far as the shorter list goes.
#[test]
fn two_lists_walked_side_by_side() {
    let text = "Transformation Pairs, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: for each kind of the kinds of the shapes and each other of the part of the kinds of the shapes before the last of the kinds of the shapes such that the size of the kind is greater than 0, an Entry from the kind, and the other

Make an Entry from a Kind and a Kind (the other):
  - path: \"/\"
  - table: the name of the kind followed by \"-\" followed by the name of the other
  - chain: nothing
  - label: \"\"
  - big: false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let out = run_with(
        &t,
        serde_json::json!({"kinds": [
            kind("K.a", "a", None, 1),
            kind("K.b", "b", None, 0),
            kind("K.c", "c", None, 3),
        ]}),
    );
    let tables: Vec<&serde_json::Value> = out["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["table"])
        .collect();
    // The second list has two elements: c has no partner; b is left out by
    // the condition.
    assert_eq!(tables, [&serde_json::json!("a-a")]);
}

/// `X minus Y`: an integer less another, read as far as the next primary.
#[test]
fn an_integer_less_another() {
    let text = "Transformation Last, version 1, from Shapes to Names.

Make a Names from a Shapes:
  - entries: an Entry from each kind of the kinds of the shapes

Make an Entry from a Kind:
  - path: \"/\"
  - table: \"\" followed by the size of the kind minus 1 minus (the size of the kind minus 3)
  - chain: nothing
  - label: \"\"
  - big: false
";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let out = run_with(
        &t,
        serde_json::json!({"kinds": [kind("K.a", "a", None, 7)]}),
    );
    assert_eq!(out["entries"][0]["table"], serde_json::json!("2"));
}

/// `the numbers from A to B`: a loop over them makes something for each
/// position of a list, as a circuit holds one (a register each).
#[test]
fn numbers_from_one_to_another() {
    let source = tuml::parse(
        "Model Buffers, version 1.\n\nA Buffers has:\n  - lists: list of Buffer\n\nA Buffer has:\n  - name: text\n  - capacity: integer\n  - labels: list of text\n",
    )
    .unwrap();
    let target = tuml::parse(
        "Model Registers, version 1.\n\nA Registers has:\n  - names: list of text\n  - total: integer\n",
    )
    .unwrap();
    let text = "Transformation Unrolling, version 1, from Buffers to Registers.\n\nMake a Registers from a Buffers:\n  - names: for each buffer of the lists of the buffers, ((for each position of the numbers from 0 to (the capacity of the buffer minus 1), (the name of the buffer followed by \"_\" followed by the position)) followed by (for each label of the labels of the buffer and each position of the numbers from 1 to 9, (the label followed by the position)))\n  - total: the number of (for each buffer of the lists of the buffers, (for each position of the numbers from 1 to the capacity of the buffer such that the position is greater than 1, the position))\n";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    let printed = tuml::transformation::print(&t);
    assert_eq!(
        tuml::transformation::parse(&printed).unwrap(),
        t,
        "{printed}"
    );
    let run = |capacity: serde_json::Value| {
        let input = serde_json::json!({"lists": [
            {"name": "samples", "capacity": 3, "labels": ["a", "b"]},
            {"name": "none", "capacity": capacity, "labels": []},
        ]});
        qed_transform::run(&t, &[&source], &target, &[input])
    };
    let out = run(0.into()).unwrap();
    let names = ["samples_0", "samples_1", "samples_2", "a1", "b2"];
    assert_eq!(out["names"], serde_json::json!(names));
    assert_eq!(out["total"], 2);
    // A bound read from a model may be anything: it is not unrolled.
    let many = run(4_000_000_000_i64.into()).unwrap_err();
    assert!(many.contains("more than 65536"), "{many}");
}

/// `the single line of`, `the sentence case of`, `the phrase of`: prose
/// inside other text.
#[test]
fn prose_inside_other_text() {
    let source =
        tuml::parse("Model Texts, version 1.\n\nA Texts has:\n  - note: optional text\n").unwrap();
    let target = tuml::parse(
        "Model Notes, version 1.\n\nA Notes has:\n  - line: optional text\n  - title: optional text\n  - part: optional text\n",
    )
    .unwrap();
    let text = "Transformation Lines, version 1, from Texts to Notes.\n\nMake a Notes from a Texts:\n  - line: the single line of the note of the texts\n  - title: the sentence case of the note of the texts\n  - part: \"it says \" followed by the phrase of the single line of the note of the texts\n";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    let run = |note: &str| {
        let input = serde_json::json!({"note": note});
        qed_transform::run(&t, &[&source], &target, &[input]).unwrap()
    };
    let out = run("how a label\n\n  rounds.");
    assert_eq!(out["line"], "how a label rounds.");
    assert_eq!(out["title"], "How a label\n\n  rounds.");
    let out = run("How a Label rounds.");
    assert_eq!(out["part"], "it says how a Label rounds");
    assert_eq!(run("")["title"], "");
}

/// `the first line of`: a note of one line, whatever the description holds.
#[test]
fn the_first_line_of_a_text() {
    let source =
        tuml::parse("Model Texts, version 1.\n\nA Texts has:\n  - note: optional text\n").unwrap();
    let target =
        tuml::parse("Model Notes, version 1.\n\nA Notes has:\n  - line: optional text\n").unwrap();
    let text = "Transformation Lines, version 1, from Texts to Notes.\n\nMake a Notes from a Texts:\n  - line: the first line of the note of the texts\n";
    let t = tuml::transformation::parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(tuml::transformation::print(&t), text);
    for (note, line) in [
        (
            serde_json::json!("One.  \nassign x = 1;"),
            serde_json::json!("One."),
        ),
        (serde_json::json!("One.\r\nTwo."), serde_json::json!("One.")),
        (serde_json::json!(""), serde_json::json!("")),
        (serde_json::Value::Null, serde_json::Value::Null),
    ] {
        let out = qed_transform::run(
            &t,
            &[&source],
            &target,
            &[serde_json::json!({"note": note})],
        );
        assert_eq!(out.unwrap()["line"], line);
    }
}
