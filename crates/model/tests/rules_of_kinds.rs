//! Rules of an abstract class and of its kinds, as the self cartridge
//! generates them (Alf's metamodel, `model/self/alf.tuml`).

/// Rules of an abstract class and of its kinds (Alf's members and
/// expressions): a rule of a kind holds for the other kinds, and one of an
/// abstract class reads the attributes it gives its kinds.
#[test]
fn generated_rules_of_abstract_classes_and_kinds_decide() {
    use tuml::alf::{Direction, Expression, Member, Parameter};
    let property = |name: &str, lower, upper| Member::Property {
        name: name.to_string(),
        description: None,
        type_name: "Integer".to_string(),
        lower,
        upper,
        ordered: false,
        nonunique: false,
        composite: false,
        initial: None,
    };
    let parameter = |name: &str| Parameter {
        name: name.to_string(),
        direction: Direction::In,
        type_name: "Integer".to_string(),
        lower: 1,
        upper: Some(1),
    };
    let operation = |names: &[&str]| Member::Operation {
        name: "spare".to_string(),
        description: None,
        parameters: names.iter().map(|n| parameter(n)).collect(),
        result_type: None,
        result_optional: false,
        result_many: false,
        r#abstract: false,
        body: Vec::new(),
    };
    assert!(property("alarmCount", 0, Some(1)).property_bounds_are_in_order());
    assert!(property("readings", 0, None).property_bounds_are_in_order());
    assert!(!property("readings", 2, Some(1)).property_bounds_are_in_order());
    assert!(operation(&["n"]).property_bounds_are_in_order());
    assert!(property("alarmCount", 0, None).member_names_are_spelled());
    assert!(!property("alarm count", 0, None).member_names_are_spelled());
    assert!(operation(&["n", "m"]).parameters_are_named_once());
    assert!(!operation(&["n", "n"]).parameters_are_named_once());
    assert!(property("x", 0, None).parameters_are_named_once());
    assert!(Expression::NaturalLiteral { value: 3 }.natural_literals_are_natural());
    assert!(!Expression::NaturalLiteral { value: -3 }.natural_literals_are_natural());
    assert!(Expression::ThisExpression.natural_literals_are_natural());
}
