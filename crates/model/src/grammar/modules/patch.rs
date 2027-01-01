//! Patches: the head (`Patch for NAME, version N.`) and the operations,
//! whose targets are the model's own names when a vocabulary is given.

use super::*;

pub(super) fn module(vocabulary: Option<&Model>) -> Module {
    Module {
        name: "patch",
        uses: &["description", "operation", "refusal"],
        rules: vec![("patch", patch_rule(vocabulary))],
    }
}

/// The uses that only a vocabulary brings: the replaced declarations'
/// heads are written with the model's names, and the rest of them with
/// these rules.
#[cfg(test)]
pub(super) const WITH_VOCABULARY: &[&str] = &[
    "article",
    "bridge_end",
    "bridge_parameter",
    "bridge_type",
    "class_body",
    "condition",
    "end",
    "examples_rest",
    "format_body",
    "literals",
    "parameter",
    "preference_items",
    "requirement_rest",
    "scenario_rest",
    "selection",
    "value",
];

/// With a vocabulary, the heads of what a patch replaces are written with
/// the model's names and the rest of each declaration's rules: the uses are
/// those of both.
pub(super) fn operations(vocabulary: Option<&Model>) -> Module {
    Module {
        name: "operations",
        uses: &[
            "instance",
            "description",
            "enumeration",
            "text_maximum",
            "class",
            "rule",
            "derived",
            "association",
            "bridge",
            "query",
            "requirement",
            "scenario",
            "examples",
            "code_element",
            "preference",
            "machine_head",
            "states",
            "machine_lines",
            "move",
            "statemachine",
            "name",
            "small_article",
            "trigger",
            // With a vocabulary: `WITH_VOCABULARY`.
            "article",
            "bridge_end",
            "bridge_parameter",
            "bridge_type",
            "class_body",
            "condition",
            "end",
            "examples_rest",
            "format_body",
            "literals",
            "parameter",
            "preference_items",
            "requirement_rest",
            "scenario_rest",
            "selection",
            "value",
        ],
        rules: patch_rules(vocabulary),
    }
}

fn patch_rule(vocabulary: Option<&Model>) -> G {
    let (name, version) = match vocabulary {
        Some(m) => (lit(&m.name), lit(&m.version.to_string())),
        None => (r("UPPER"), r("NUMBER")),
    };
    let patch = seq(vec![
        lit("Patch"),
        lit("for"),
        name,
        lit(","),
        lit("version"),
        version,
        lit("."),
        d(),
        plus(r("operation")),
    ]);
    alt(vec![patch, r("refusal")])
}

/// The answer that says no (step 63b), as `model/grammar/refusal.print.ebnf`
/// writes it: it names what a patch may remove, if anything.
fn refusal_rule(vocabulary: Option<&Model>) -> G {
    let named = vocabulary.is_none_or(|m| {
        !(m.classes.is_empty()
            && m.enums.is_empty()
            && m.associations.is_empty()
            && m.instances.is_empty())
    });
    let to = named.then(|| {
        opt(seq(vec![
            lit("to"),
            r("removable"),
            star(seq(vec![lit("and"), r("removable")])),
        ]))
    });
    let parts = [Some(phrase("This cannot be done")), to];
    let mut parts: Vec<G> = parts.into_iter().flatten().collect();
    parts.extend([phrase(", because :"), r("description")]);
    seq(parts)
}

fn patch_rules(vocabulary: Option<&Model>) -> Vec<(&'static str, G)> {
    let mut operations = vec![
        seq(vec![lit("Add"), lit(":"), plus(r("patch_declaration"))]),
        seq(vec![lit("Replace"), lit(":"), plus(r("replacement"))]),
        seq(vec![lit("Remove"), r("removable"), lit(".")]),
    ];
    // Only a model with instances has values of instances to change.
    if vocabulary.is_none_or(|m| !m.instances.is_empty()) {
        operations.push(seq(vec![lit("Change"), lit(":"), plus(r("instance"))]));
    }
    // Only a model with operations has operations to remove.
    if vocabulary.is_none_or(|m| !m.operations.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove operation"),
            r("removable_operation"),
            lit("."),
        ]));
    }
    // Only a model with queries has queries to remove.
    if vocabulary.is_none_or(|m| !m.queries.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove query"),
            r("removable_query"),
            lit("."),
        ]));
    }
    // Only a model with requirements has requirements to remove.
    if vocabulary.is_none_or(|m| !m.requirements.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove requirement"),
            r("removable_requirement"),
            lit("."),
        ]));
    }
    // Only a model with scenarios has scenarios to remove.
    if vocabulary.is_none_or(|m| !m.scenarios.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove scenario"),
            r("removable_scenario"),
            lit("."),
        ]));
    }
    if vocabulary.is_none_or(|m| !m.examples.is_empty()) {
        operations.push(seq(vec![
            phrase("Remove examples of"),
            r("removable_examples"),
            lit("."),
        ]));
    }
    operations.push(seq(vec![phrase("Remove from"), r("removal")]));
    // Declarations to another model (a patch of its own; step 32b).
    operations.push(seq(vec![
        lit("Move"),
        r("removable"),
        star(seq(vec![alt(vec![lit(","), lit("and")]), r("removable")])),
        lit("to"),
        r("UPPER"),
        lit("."),
        d(),
    ]));
    // Models of the directory the model then uses (step 38a).
    operations.push(seq(vec![
        lit("Use"),
        r("UPPER"),
        star(seq(vec![alt(vec![lit(","), lit("and")]), r("UPPER")])),
        lit("."),
    ]));
    // What the patch was written against (step 61a) is written by tools: a
    // writer offered the names of a model is not offered it.
    if vocabulary.is_none() {
        operations.push(seq(vec![
            phrase("Written against"),
            alt(vec![
                seq(vec![lit(":"), plus(r("patch_declaration"))]),
                seq(vec![phrase("nothing it names"), lit(".")]),
            ]),
        ]));
    }
    let mut rules = vec![
        ("refusal", refusal_rule(vocabulary)),
        ("operation", alt(operations)),
        (
            "patch_declaration",
            alt(vec![
                r("enumeration"),
                r("text_maximum"),
                r("class"),
                r("rule"),
                r("derived"),
                r("patch_statemachine"),
                r("association"),
                r("bridge"),
                r("query"),
                r("requirement"),
                r("scenario"),
                r("examples"),
                r("code_element"),
                r("instance"),
                r("preference"),
            ]),
        ),
        (
            "patch_statemachine",
            seq(vec![
                r("machine_head"),
                opt(r("states")),
                opt(r("machine_lines")),
            ]),
        ),
    ];
    match vocabulary {
        None => rules.extend([
            (
                "replacement",
                alt(vec![
                    r("enumeration"),
                    r("text_maximum"),
                    r("class"),
                    r("rule"),
                    r("derived"),
                    r("statemachine"),
                    r("association"),
                    r("bridge"),
                    r("query"),
                    r("requirement"),
                    r("scenario"),
                    r("examples"),
                    r("code_element"),
                    r("instance"),
                    r("preference"),
                ]),
            ),
            ("removable", r("UPPER")),
            ("removable_operation", r("name")),
            ("removable_query", r("name")),
            ("removable_requirement", r("STRING")),
            ("removable_scenario", r("STRING")),
            (
                "removable_examples",
                alt(vec![seq(vec![r("small_article"), r("UPPER")]), r("name")]),
            ),
            (
                "removal",
                alt(vec![
                    seq(vec![
                        phrase("state machine"),
                        r("UPPER"),
                        lit("for"),
                        r("small_article"),
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("machine_item")])),
                    ]),
                    seq(vec![
                        r("small_article"),
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("type_item")])),
                    ]),
                    seq(vec![
                        r("UPPER"),
                        lit(":"),
                        plus(seq(vec![lit("-"), r("name")])),
                    ]),
                ]),
            ),
            (
                "machine_item",
                alt(vec![
                    seq(vec![lit("state"), r("UPPER")]),
                    seq(vec![r("trigger"), lit(","), r("move")]),
                    seq(vec![alt(vec![lit("entering"), lit("leaving")]), r("UPPER")]),
                ]),
            ),
            (
                "type_item",
                alt(vec![
                    seq(vec![lit("Rule"), r("STRING")]),
                    seq(vec![lit("Preference"), r("STRING")]),
                    seq(vec![lit("the"), r("name")]),
                    seq(vec![phrase("State machine"), r("UPPER")]),
                    r("UPPER"),
                    r("name"),
                ]),
            ),
        ]),
        Some(m) => rules.extend(vocabulary_rules(m)),
    }
    rules
}
