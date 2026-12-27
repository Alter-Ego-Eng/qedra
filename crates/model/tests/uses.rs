//! Models that use models (step 32a): the types of a used model are in
//! scope; cycles of uses are read together; a used model's classes get
//! their rules where they are declared.

use tuml::workspace;

fn dir(files: &[(&str, &str)]) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "qed-uses-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

const CATALOG: &str = "Model Catalog, version 1.

A Size is one of: Small, Large.

A Product has:
  - price: integer from 1 to 1000
  - size: Size
";

#[test]
fn a_used_model_brings_its_types() {
    let d = dir(&[
        ("catalog.tuml", CATALOG),
        (
            "orders.tuml",
            "Model Orders, version 1, uses Catalog.

An Order has:
  - lines: list of Product
  - wanted: Size

Rule \"priced\" for an Order:
  for each product of the lines, the price of the product is at least 1.
",
        ),
    ]);
    let m = workspace::parse_file(&d.join("orders.tuml")).unwrap();
    // Only the model's own classes; the used ones are referred to.
    assert_eq!(m.classes.len(), 1);
    assert_eq!(m.uses, vec!["Catalog".to_string()]);
    let used = workspace::used_models(&d.join("orders.tuml")).unwrap();
    let all = workspace::compose(&m, &used);
    assert_eq!(all.classes.len(), 2);
    assert_eq!(all.enums.len(), 1);
}

#[test]
fn rules_of_a_used_class_belong_to_its_model() {
    let d = dir(&[
        ("catalog.tuml", CATALOG),
        (
            "orders.tuml",
            "Model Orders, version 1, uses Catalog.

Rule \"cheap\" for a Product:
  the price is at most 10.
",
        ),
    ]);
    let e = workspace::parse_file(&d.join("orders.tuml")).unwrap_err();
    assert!(
        e.contains("Product is declared by Catalog: write its rules"),
        "{e}"
    );
}

#[test]
fn a_name_declared_twice_is_an_error() {
    let d = dir(&[
        ("catalog.tuml", CATALOG),
        (
            "orders.tuml",
            "Model Orders, version 1, uses Catalog.

A Product has:
  - n: integer from 0 to 1
",
        ),
    ]);
    let e = workspace::parse_file(&d.join("orders.tuml")).unwrap_err();
    assert!(
        e.contains("Product is already declared by Catalog, which this model uses"),
        "{e}"
    );
}

#[test]
fn models_in_a_cycle_are_read_together() {
    let d = dir(&[
        (
            "core.tuml",
            "Model Core, version 1, uses Exprs.

An Attribute has:
  - initial: optional Expr
",
        ),
        (
            "exprs.tuml",
            "Model Exprs, version 1, uses Core.

An Expr is abstract.

A Ref is a kind of Expr and has:
  - attr: reference to Attribute
",
        ),
    ]);
    let core = workspace::parse_file(&d.join("core.tuml")).unwrap();
    let exprs = workspace::parse_file(&d.join("exprs.tuml")).unwrap();
    assert_eq!(core.classes[0].name, "Attribute");
    assert_eq!(exprs.classes.len(), 2);
}

#[test]
fn a_used_model_not_found_brings_nothing() {
    let d = dir(&[(
        "orders.tuml",
        "Model Orders, version 1, uses Catalog.

An Order has:
  - n: integer from 0 to 1
",
    )]);
    assert!(workspace::parse_file(&d.join("orders.tuml")).is_ok());
}

#[test]
fn two_files_of_one_name_matter_only_when_used() {
    let shop = "Model Shop, version 1.\n\nA Basket has:\n  - n: integer from 0 to 1\n";
    let d = dir(&[("a.tuml", shop), ("b.tuml", shop)]);
    assert!(workspace::parse_file(&d.join("a.tuml")).is_ok());
    std::fs::write(
        d.join("c.tuml"),
        "Model Till, version 1, uses Shop.\n\nA Till has:\n  - basket: Basket\n",
    )
    .unwrap();
    let e = workspace::parse_file(&d.join("c.tuml")).unwrap_err();
    assert!(e.contains("both declare the model Shop"), "{e}");
}

#[test]
fn a_forward_declaration_names_a_type_of_another_model_by_reference() {
    let core = "Model Core, version 1, uses Exprs.

An Attribute has:
  - initial: optional Expr
";
    let exprs = "Model Exprs, version 1.

An Attribute is defined in Core.

An Expr is abstract.

A Ref is a kind of Expr and has:
  - attr: reference to Attribute
";
    let d = dir(&[("core.tuml", core), ("exprs.tuml", exprs)]);
    let e = workspace::parse_file(&d.join("exprs.tuml")).unwrap();
    assert_eq!(e.declared[0].model.as_deref(), Some("Core"));
    // It prints back as written.
    assert!(
        tuml::print(&e)
            .unwrap()
            .contains("An Attribute is defined in Core.\n")
    );
    let c = workspace::parse_file(&d.join("core.tuml")).unwrap();
    let used = workspace::used_models(&d.join("core.tuml")).unwrap();
    // Composed, the class replaces the declaration.
    assert!(workspace::compose(&c, &used).declared.is_empty());
    // Only by reference.
    std::fs::write(
        d.join("exprs.tuml"),
        exprs.replace("reference to Attribute", "Attribute"),
    )
    .unwrap();
    let err = workspace::parse_file(&d.join("exprs.tuml")).unwrap_err();
    assert!(err.contains("write \"reference to Attribute\""), "{err}");
    // A declaration that does not hold.
    std::fs::write(d.join("exprs.tuml"), exprs).unwrap();
    std::fs::write(d.join("core.tuml"), core.replace("An Attribute", "A Field")).unwrap();
    let err = workspace::parse_file(&d.join("core.tuml")).unwrap_err();
    assert!(
        err.contains(
            "Exprs says Attribute is defined in Core, but Core declares no class Attribute"
        ),
        "{err}"
    );
}

/// What a requirement names is found without the classes above the one it is
/// for, which may be of another model.
#[test]
fn a_requirement_for_a_kind_of_a_used_class_is_printed() {
    let base =
        "Model Base, version 1.\n\nA Device has:\n  - power: integer from 0 to 9, initially 0\n";
    let own = "Model Own, version 1, uses Base.\n\nA Pump is a kind of Device and has:\n  - rate: integer from 0 to 9, initially 0\n\nRequirement \"SRS-1 bounded\" for a Pump:\n> The rate is bounded.\n  - the rate\n";
    let used = [tuml::parse(base).unwrap()];
    let model = tuml::tuml::parse_with(own, &used).unwrap();
    assert_eq!(tuml::print(&model).unwrap(), own);
    // Never left out: a name that is not in the model is an error.
    let inherits = own.replace("- the rate", "- the power");
    let model = tuml::tuml::parse_with(&inherits, &used).unwrap();
    let e = tuml::print(&model).unwrap_err().to_string();
    assert!(e.contains("Device.power"), "{e}");
}
