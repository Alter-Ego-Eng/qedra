//! Library operations (step 11c): operations with a body of cases, proved
//! against their contracts; syntax, resolution, printing and context.

use tuml::Detail;
use tuml::ir::{BinaryOp, Expr};

const PROBE: &str = include_str!("../../../model/domain/probe.tuml");

#[test]
fn cases_resolve_in_order() {
    let m = tuml::parse(PROBE).unwrap();
    let margin = m.operations.iter().find(|o| o.id == "faultMargin").unwrap();
    assert_eq!(margin.cases.len(), 3);
    assert!(matches!(
        &margin.cases[0].condition,
        Some(Expr::Binary {
            op: BinaryOp::Or,
            ..
        })
    ));
    assert!(matches!(
        &margin.cases[1].result,
        Some(Expr::Binary {
            op: BinaryOp::Sub,
            ..
        })
    ));
    assert!(margin.cases[2].condition.is_none());
    let median = m.operations.iter().find(|o| o.id == "median").unwrap();
    assert!(median.cases.is_empty());
}

#[test]
fn context_shows_contracts_below_the_full_level() {
    let m = tuml::parse(PROBE).unwrap();
    let summary = tuml::print_with(&m, Detail::Summary).unwrap();
    assert!(summary.contains(
        "Operation fault margin with raw (integer from 0 to 4095) gives integer from 0 to 2000.\n"
    ));
    assert!(!summary.contains("4000 minus the raw otherwise"));
    // The contract alone is still a valid model.
    assert!(tuml::parse(&summary).is_ok());
    let full = tuml::print_with(&m, Detail::Full).unwrap();
    assert_eq!(full, PROBE);
}

#[test]
fn mistakes_are_explained() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let head = "Model M, version 1.\n\nOperation f with x (integer from 0 to 9) gives integer from 0 to 9:\n";
    assert_eq!(
        err(&format!("{head}  - 3 when the x is less than 3\n")),
        "line 4, column 7: expected \"if\" or \"otherwise\", found \"when\""
    );
    assert_eq!(
        err(&format!("{head}  - the y otherwise\n")),
        "line 4, column 9: the operation has no parameter \"y\": its body sees only its parameters"
    );
    assert_eq!(
        err("Model M, version 1.\n\nOperation f gives integer from 0 to 9:\n"),
        "line 4, column 1: expected \"-\", found the end of the file"
    );
}

#[test]
fn patches_replace_a_body() {
    let patched = tuml::apply(
        PROBE,
        "Patch for Probe, version 1.\n\nReplace:\n  Operation classify with raw (integer from 0 to 4095) gives Status:\n    - Faulty if the raw is greater than 4000\n    - Stable otherwise\n",
    )
    .unwrap();
    let classify = patched
        .operations
        .iter()
        .find(|o| o.id == "classify")
        .unwrap();
    assert_eq!(classify.cases.len(), 2);
    assert!(classify.description.is_none());
}

const CALLS: &str = include_str!("../../../model/fixtures/gate/library-calls.tuml");

/// Calls in values (step 35d): kept in the IR as written, printed back, and
/// expanded into the operation's cases by the model lowering.
#[test]
fn calls_resolve_print_back_and_expand() {
    let model = tuml::parse(CALLS).unwrap();
    let rule = &model.classes[0].invariants[0].expr;
    let Expr::Binary { rhs, .. } = rule else {
        panic!("a comparison: {rule:?}")
    };
    assert!(
        matches!(rhs.as_ref(), Expr::Invoke { operation, args } if operation == "safeMargin" && args.len() == 1),
        "{rhs:?}"
    );
    assert_eq!(tuml::print(&model).unwrap(), CALLS);
    let lowered = tuml::lowering::lower(&model);
    let json = serde_json::to_string(&lowered).unwrap();
    assert!(!json.contains("Invoke"), "every call is expanded");
    // The argument is put for the parameter: the rule reads the raw, the
    // guard the event's value.
    let rule = serde_json::to_string(&lowered.classes[0].invariants[0].expr).unwrap();
    assert!(rule.contains("\"AttrRef\""), "{rule}");
    assert!(!rule.contains("\"ParamRef\""), "{rule}");
}

#[test]
fn calls_are_refused_where_they_could_not_end_or_refuse() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let head = "Model M, version 1.\n\n";
    // Itself, or one written after: calls end.
    let own = format!(
        "{head}Operation f with x (integer from 0 to 9) gives integer from 0 to 9:\n  - the result of f with (the x) otherwise\n"
    );
    assert!(
        err(&own).contains("there is no operation \"f\" written before this value"),
        "{}",
        err(&own)
    );
    // A bridge, or an operation that may refuse, is not a value.
    let bridge = format!(
        "{head}Operation g with x (integer from 0 to 9) gives integer from 0 to 9.\n\nOperation f with x (integer from 0 to 9) gives integer from 0 to 9:\n  - the result of g with (the x) otherwise\n"
    );
    assert!(
        err(&bridge).contains("is a bridge to a library"),
        "{}",
        err(&bridge)
    );
    let arity = format!(
        "{head}Operation g with x (integer from 0 to 9) gives integer from 0 to 9:\n  - the x otherwise\n\nOperation f with x (integer from 0 to 9) gives integer from 0 to 9:\n  - the result of g otherwise\n"
    );
    assert!(
        err(&arity).contains("takes 1 values, given 0"),
        "{}",
        err(&arity)
    );
}

#[test]
fn operations_that_call_themselves_name_a_measure_and_are_kept() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/dial.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let rem = &model.operations[0];
    assert_eq!(rem.measure.as_deref(), Some("n"));
    assert_eq!(tuml::print(&model).unwrap(), text);
    // Calls of `remainder` stay calls; those of `weekday` are expanded.
    let json = serde_json::to_string(&tuml::lowering::lower(&model)).unwrap();
    assert!(json.contains("\"operation\":\"remainder\""), "{json}");
    assert!(!json.contains("\"operation\":\"weekday\""), "{json}");
}

#[test]
fn measures_are_parameters_of_operations_with_a_body() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let head = "Model M, version 1.\n\n";
    let missing = format!(
        "{head}Operation f with x (integer from 0 to 9) gives integer from 0 to 9, decreasing the y:\n  - the x otherwise\n"
    );
    assert!(
        err(&missing).contains("the operation has no parameter \"y\" to decrease"),
        "{}",
        err(&missing)
    );
    let bridge = format!(
        "{head}Operation f with x (integer from 0 to 9) gives integer from 0 to 9, decreasing the x.\n"
    );
    assert!(
        err(&bridge).contains("only an operation with a body calls itself"),
        "{}",
        err(&bridge)
    );
}

#[test]
fn values_computed_in_rounds_resolve_and_print_back() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/rounds.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let Some(Expr::Repeat {
        var, rounds, stop, ..
    }) = &model.operations[0].cases[0].result
    else {
        panic!("a value computed in rounds")
    };
    assert_eq!((var.as_str(), *rounds), ("x", 150));
    assert!(matches!(
        stop.as_ref(),
        Expr::Binary {
            op: BinaryOp::Lt,
            ..
        }
    ));
    assert_eq!(tuml::print(&model).unwrap(), text);
}

#[test]
fn values_computed_in_rounds_are_bounded_and_named_apart() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let op = |body: &str| {
        format!(
            "Model M, version 1.\n\nOperation f with n (integer from 0 to 9) gives integer from 0 to 9:\n  - {body} otherwise\n"
        )
    };
    let many = op(
        "(starting at the n, the x becomes the x minus 1 until the x is less than 1, at most 20000 times)",
    );
    assert!(err(&many).contains("1 to 10000 rounds"), "{}", err(&many));
    let taken = op(
        "(starting at the n, the n becomes the n minus 1 until the n is less than 1, at most 9 times)",
    );
    assert!(
        err(&taken).contains("already names an attribute or parameter"),
        "{}",
        err(&taken)
    );
}

#[test]
fn sums_over_lists_resolve_and_print_back() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/basket.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let Some(Expr::Binary { lhs, .. }) = model.classes[0].invariants.first().map(|i| &i.expr)
    else {
        panic!("a comparison")
    };
    let Expr::Accumulate { var, list, value } = lhs.as_ref() else {
        panic!("a sum over a list")
    };
    assert_eq!((var.as_str(), list.as_str()), ("item", "Basket.items"));
    assert!(matches!(value.as_ref(), Expr::ParamRef { name } if name == "item"));
    assert_eq!(tuml::print(&model).unwrap(), text);
}

#[test]
fn sums_are_over_lists_of_the_object() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let base = "Model M, version 1.\n\nA Box has:\n  - sizes: list of at most 4 integer from 0 to 9\n  - total: integer from 0 to 9, initially 0\n\nRule \"small\" for a Box:\n  ";
    let missing = format!("{base}(the sum, for each size, of the size) is at most 9.\n");
    assert!(
        err(&missing).contains("for each VALUE of the LIST"),
        "{}",
        err(&missing)
    );
    let taken =
        format!("{base}(the sum, for each total of the sizes, of the total) is at most 9.\n");
    assert!(err(&taken).contains("already names"), "{}", err(&taken));
}

#[test]
fn operations_of_a_class_read_its_attributes_and_print_back() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/pool.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let share = model.operations.iter().find(|o| o.id == "share").unwrap();
    assert_eq!(share.context.as_deref(), Some("Pool"));
    let Some(Expr::Binary { lhs, .. }) = &share.cases[1].result else {
        panic!("the slots minus the extra")
    };
    assert!(matches!(lhs.as_ref(), Expr::AttrRef { attr } if attr == "Pool.slots"));
    assert_eq!(tuml::print(&model).unwrap(), text);
}

#[test]
fn operations_of_a_class_are_called_by_that_class_only() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let base = "Model M, version 1.\n\nA Tank has:\n  - level: integer from 0 to 9, initially 0\n\nA Pipe has:\n  - flow: integer from 0 to 9, initially 0\n\nOperation room for a Tank gives integer from 0 to 9:\n  - 9 minus the level if the level is at most 9\n  - 0 otherwise\n\n";
    let library = format!(
        "{base}Operation twice gives integer from 0 to 9:\n  - the result of room otherwise\n"
    );
    assert!(
        err(&library).contains("is an operation of a Tank"),
        "{}",
        err(&library)
    );
    let other =
        format!("{base}Rule \"slow\" for a Pipe:\n  the flow is at most the result of room.\n");
    assert!(
        err(&other).contains("is an operation of a Tank"),
        "{}",
        err(&other)
    );
    let own =
        format!("{base}Rule \"some room\" for a Tank:\n  the result of room is at least 0.\n");
    assert!(tuml::parse(&own).is_ok(), "{:?}", tuml::parse(&own).err());
    let recursive = "Model M, version 1.\n\nA Tank has:\n  - level: integer from 0 to 9, initially 0\n\nOperation down for a Tank with n (integer from 0 to 9) gives integer from 0 to 9, decreasing the n:\n  - 0 if the n is equal to 0\n  - the result of down with (the n minus 1) otherwise\n";
    // An operation of a class may call itself with a decreasing measure.
    let model = tuml::parse(recursive).unwrap();
    assert_eq!(model.operations[0].context.as_deref(), Some("Tank"));
    assert_eq!(model.operations[0].measure.as_deref(), Some("n"));
    assert_eq!(tuml::print(&model).unwrap(), recursive);
}

#[test]
fn queries_follow_associations_of_their_class_and_print_back() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/bom.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let below = model
        .queries
        .iter()
        .find(|q| q.id == "query.partsBelow")
        .unwrap();
    assert_eq!(below.context.as_deref(), Some("Part"));
    assert_eq!(below.selects.as_deref(), Some("Part"));
    assert_eq!(below.follows.as_deref(), Some("Assembly.components"));
    let above = model
        .queries
        .iter()
        .find(|q| q.id == "query.assembliesAbove")
        .unwrap();
    assert_eq!(above.follows.as_deref(), Some("Assembly.assembly"));
    assert_eq!(above.projection.as_deref(), Some("Part.name"));
    assert_eq!(tuml::print(&model).unwrap(), text);
}

#[test]
fn queries_follow_only_associations_of_their_class_with_itself() {
    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let base = "Model M, version 1.\n\nA Part has:\n  - stock: integer from 0 to 9, initially 0\n\nA Supplier has:\n  - rating: integer from 0 to 9, initially 0\n\nAssociation Assembly:\n  - assembly: optional Part\n  - components: list of Part\n\nAssociation Supply:\n  - supplier: optional Supplier\n  - supplies: list of Part\n\n";
    let other =
        format!("{base}Query suppliers for a Part:\n  each Part reachable through the supplier.\n");
    assert!(
        err(&other).contains("is not an end of an association of a Part with itself")
            && err(&other).contains("assembly, components"),
        "{}",
        err(&other)
    );
    let finder = format!("{base}Query below:\n  each Part reachable through the components.\n");
    assert!(
        err(&finder).contains("starts from an object"),
        "{}",
        err(&finder)
    );
    let class = format!(
        "{base}Query below for a Part:\n  each Supplier reachable through the components.\n"
    );
    assert!(
        err(&class).contains("write \"each Part\""),
        "{}",
        err(&class)
    );
    let none = "Model M, version 1.\n\nA Part has:\n  - stock: integer from 0 to 9, initially 0\n\nQuery below for a Part:\n  each Part reachable through the components.\n";
    assert!(
        err(none).contains("no association relates a Part with other Part objects"),
        "{}",
        err(none)
    );
    let ok = format!(
        "{base}Query below for a Part:\n  each Part reachable through the components such that the stock is equal to 0.\n"
    );
    assert!(tuml::parse(&ok).is_ok(), "{:?}", tuml::parse(&ok).err());
}

#[test]
fn queries_order_their_answers_by_a_comparable_key() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../model/fixtures/bom.tuml"
    ))
    .unwrap();
    let model = tuml::parse(&text).unwrap();
    let find = |id: &str| model.queries.iter().find(|q| q.id == id).unwrap();
    let stocked = find("query.stockedParts").ordering.clone().unwrap();
    assert_eq!(stocked.key.as_deref(), Some("Part.stock"));
    assert!(stocked.descending);
    let names = find("query.partNames").ordering.clone().unwrap();
    assert_eq!(names.key.as_deref(), Some("Part.name"));
    assert!(!names.descending);
    assert_eq!(find("query.partsBelow").ordering, None);
    assert_eq!(tuml::print(&model).unwrap(), text);

    let err = |text: &str| tuml::parse(text).unwrap_err().to_string();
    let base = "Model M, version 1.\n\nA Colour is one of: Red, Blue.\n\nA Part has:\n  - name: text of at most 9 characters\n  - stock: integer from 0 to 9, initially 0\n  - colour: Colour\n\nA Bin has:\n  - counts: list of at most 4 integer from 0 to 9\n\n";
    let colour = format!("{base}Query parts:\n  each Part, ordered by the colour.\n");
    assert!(
        err(&colour)
            .contains("no single integer, decimal, text, moment or date attribute \"colour\""),
        "{}",
        err(&colour)
    );
    let distinct =
        format!("{base}Query names:\n  the distinct name of each Part, ordered by the stock.\n");
    assert!(
        err(&distinct).contains("distinct values are ordered by themselves"),
        "{}",
        err(&distinct)
    );
    let list = format!(
        "{base}Query sorted for a Bin:\n  each count of the counts, ordered by the stock.\n"
    );
    assert!(
        err(&list).contains("write \"ordered by the count\""),
        "{}",
        err(&list)
    );
    let sorted = format!(
        "{base}Query sorted for a Bin:\n  each count of the counts such that the count is greater than 0, ordered by the count, highest first.\n"
    );
    let model = tuml::parse(&sorted).unwrap();
    let o = model.queries[0].ordering.clone().unwrap();
    assert_eq!((o.key, o.descending), (None, true));
    assert_eq!(tuml::print(&model).unwrap(), sorted);
}

/// A list of objects is ordered by an attribute of its elements' class
/// (step 27, for the self metamodels); one that is not comparable is
/// refused with the class named.
#[test]
fn lists_of_objects_are_ordered_by_an_attribute_of_their_elements() {
    let base = "Model Stock, version 1.\n\nA Part has:\n  - name: text of at most 20 characters\n  - stock: integer from 0 to 9\n  - spare: boolean\n\nA Bin has:\n  - parts: list of Part\n\n";
    let model = tuml::parse(&format!(
        "{base}Query by stock for a Bin:\n  each part of the parts, ordered by the stock, highest first.\n"
    ))
    .unwrap();
    let o = model.queries[0].ordering.clone().unwrap();
    assert_eq!((o.key.as_deref(), o.descending), (Some("Part.stock"), true));
    let err = tuml::parse(&format!(
        "{base}Query by spare for a Bin:\n  each part of the parts, ordered by the spare.\n"
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("Part has no single integer, decimal, text, moment or date attribute"),
        "{err}"
    );
}

/// Rules with parameters and `is one of` the values an object collects
/// (step 28c); a single value after `one of` keeps meaning `is equal to`.
#[test]
fn rules_take_parameters_and_values_are_one_of_what_an_object_collects() {
    let base = "Model Catalogue, version 1.\n\nA Product has:\n  - code: text of at most 8 characters\n\nA Catalogue has:\n  - name: text of at most 20 characters\n  - products: list of Product\n\nAn Order has:\n  - catalogue: text of at most 20 characters\n  - code: text of at most 8 characters\n  - other: text of at most 8 characters\n\n";
    let rule = "Rule \"from its catalogue\" for an Order with source (Catalogue):\n  the catalogue is equal to the name of the source and not (the code is one of the codes of the products of the source).\n";
    let text = format!("{base}{rule}");
    let model = tuml::parse(&text).unwrap();
    let inv = &model.classes[2].invariants[0];
    assert_eq!(inv.params.len(), 1);
    assert_eq!(inv.params[0].name, "source");
    let tuml::ir::Expr::Binary { rhs, .. } = &inv.expr else {
        panic!("{:?}", inv.expr);
    };
    let tuml::ir::Expr::Unary { operand, .. } = &**rhs else {
        panic!("{rhs:?}");
    };
    let tuml::ir::Expr::OneOf { object, parts, .. } = &**operand else {
        panic!("{operand:?}");
    };
    assert_eq!(
        **object,
        tuml::ir::Expr::ParamRef {
            name: "source".into()
        }
    );
    assert_eq!(parts[0].path, ["Catalogue.products"]);
    assert_eq!(tuml::print(&model).unwrap(), text, "printed as written");
    // `is not one of` is the negation, printed canonically.
    let negated = text.replace("not (the code is one of", "(the code is not one of");
    assert_eq!(tuml::parse(&negated).unwrap(), model);
    // A single value: `is equal to`, as before.
    let single = format!("{base}Rule \"same\" for an Order:\n  the code is one of the other.\n");
    let m = tuml::parse(&single).unwrap();
    assert!(
        matches!(
            &m.classes[2].invariants[0].expr,
            tuml::ir::Expr::Binary {
                op: tuml::ir::BinaryOp::Eq,
                ..
            }
        ),
        "{:?}",
        m.classes[2].invariants[0].expr
    );
    // Parts are read from one object.
    let two = format!(
        "{base}Rule \"two\" for an Order with source (Catalogue) and other catalogue (Catalogue):\n  the code is one of the codes of the products of the source followed by the codes of the products of the other catalogue.\n"
    );
    let err = tuml::parse(&two).unwrap_err().to_string();
    assert!(err.contains("one object"), "{err}");
}

/// `… are distinct` (step 28c): lists collected through objects, joined by
/// `followed by`; printed back as written; parts of one type only.
#[test]
fn values_collected_through_lists_are_distinct() {
    let base = "Model Shop, version 1.\n\nA Line has:\n  - code: text of at most 8 characters\n  - amount: integer from 0 to 9\n\nAn Order has:\n  - code: text of at most 8 characters\n  - lines: list of Line\n  - notes: list of at most 4 text of at most 8 characters\n\nA Shop has:\n  - name: text of at most 8 characters\n  - orders: list of Order\n\n";
    let rule = "Rule \"codes are unique\" for a Shop:\n  the codes of the orders followed by the codes of the lines of the orders are distinct.\n";
    let text = format!("{base}{rule}");
    let model = tuml::parse(&text).unwrap();
    let tuml::ir::Expr::AllDistinct { parts } = &model.classes[2].invariants[0].expr else {
        panic!("{:?}", model.classes[2].invariants[0].expr);
    };
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1].path, ["Shop.orders", "Order.lines"]);
    assert_eq!(parts[1].key.as_deref(), Some("Line.code"));
    assert_eq!(tuml::print(&model).unwrap(), text, "printed as written");
    // A list of values needs no key.
    let notes = format!(
        "{base}Rule \"notes are unique\" for a Shop:\n  the notes of the orders are distinct.\n"
    );
    tuml::parse(&notes).unwrap();
    for (bad, why) in [
        (
            "the codes of the orders followed by the amounts of the lines of the orders",
            "one type",
        ),
        ("the lines of the orders", "compares values"),
        ("the name", "a list read from the object"),
    ] {
        let err = tuml::parse(&format!(
            "{base}Rule \"bad\" for a Shop:\n  {bad} are distinct.\n"
        ))
        .unwrap_err()
        .to_string();
        assert!(err.contains(why), "{bad}: {err}");
    }
}

/// `2 to the power of …` (step 28c): tighter than `times`, printed back as
/// written; any other base is refused.
#[test]
fn powers_of_two() {
    let base = "Model Bits, version 1.\n\nA Word has:\n  - bits: integer from 1 to 32, initially 8\n  - max: integer from 0 to 4294967295, initially 255\n\n";
    let rule = "Rule \"the max fits\" for a Word:\n  the max is equal to 2 to the power of the bits minus 1 and the max is at most 2 to the power of (the bits minus 1) times 2.\n";
    let text = format!("{base}{rule}");
    let model = tuml::parse(&text).unwrap();
    assert_eq!(tuml::print(&model).unwrap(), text, "printed as written");
    let tuml::ir::Expr::Binary { lhs, .. } = &model.classes[0].invariants[0].expr else {
        panic!()
    };
    let tuml::ir::Expr::Binary { rhs, .. } = lhs.as_ref() else {
        panic!()
    };
    // `2 to the power of the bits minus 1` is the power, less one.
    assert!(matches!(
        rhs.as_ref(),
        tuml::ir::Expr::Binary { op: tuml::ir::BinaryOp::Sub, lhs, .. }
            if matches!(lhs.as_ref(), tuml::ir::Expr::PowerOfTwo { .. })
    ));
    let err = tuml::parse(&format!(
        "{base}Rule \"three\" for a Word:\n  the max is at least 3 to the power of the bits.\n"
    ))
    .unwrap_err()
    .to_string();
    assert!(err.contains("only powers of two"), "{err}");
}

/// Navigation through associations (step 28d): `the customer` and `the X
/// of the customer` follow an end holding one object, even when the
/// association is written after the rule; a list end is read as a list.
#[test]
fn far_ends_of_associations() {
    let text = "Model Shop, version 1.\n\nA Country has:\n  - code: text\n\nA Customer has:\n  - blocked: boolean\n\nAn Order has:\n  - total: integer from 0 to 100\n\nRule \"open customer\" for an Order:\n  the blocked of the customer is equal to false and the code of the country of the customer is not equal to \"XX\".\n\nAssociation Places:\n  - customer: Customer\n  - orders: list of Order\n\nAssociation Lives:\n  - residents: list of Customer\n  - country: Country\n";
    let model = tuml::parse(text).unwrap();
    assert_eq!(tuml::print(&model).unwrap(), text, "printed as written");
    let json = serde_json::to_string(&model.classes[2].invariants[0].expr).unwrap();
    assert!(
        json.contains(r#"{"Linked":{"end":"Places.customer"}}"#),
        "{json}"
    );
    assert!(
        json.contains(r#""end":"Lives.country""#) && json.contains("LinkedFrom"),
        "{json}"
    );
    let err = tuml::parse(&text.replace(
        "Rule \"open customer\" for an Order:\n  the blocked of the customer is equal to false and the code of the country of the customer is not equal to \"XX\".",
        "Rule \"few\" for a Customer:\n  the total of the orders is at most 3.",
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("read it with \"the number of the orders\""),
        "{err}"
    );
    // An end that may be empty is an optional value: `is present` says
    // whether it is there; a required end cannot be absent.
    let optional = text
        .replace(
            "  - customer: Customer\n",
            "  - customer: optional Customer\n",
        )
        .replace(
            "the blocked of the customer is equal to false and",
            "the customer is present and",
        );
    let model = tuml::parse(&optional).unwrap_or_else(|e| panic!("{e}"));
    let json = serde_json::to_string(&model.classes[2].invariants[0].expr).unwrap();
    assert!(json.contains("Presence"), "{json}");
    let err = tuml::parse(&text.replace(
        "the blocked of the customer is equal to false and",
        "the customer is present and",
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("only an optional value can be present"),
        "{err}"
    );
}
