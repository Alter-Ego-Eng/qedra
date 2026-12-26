//! Printing Alf from its printing grammar (steps 54b, 54c): a model of the
//! Alf metamodel (`tuml::alf`) is printed by walking
//! `model/grammar/alf.print.ebnf`, and the text reads back with Alf's own
//! grammar, `model/grammar/alf.ebnf` (54e).

use tuml::alf::*;
use tuml::grammar::{printing::parse_ebnf, recognize::recognize, unparse::print};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn grammar(file: &str) -> tuml::grammars::PrintingGrammar {
    let path = format!("{ROOT}/model/grammar/{file}");
    parse_ebnf(file, &std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn name(n: &str) -> Expression {
    Expression::NameExpression { name: n.into() }
}

fn property(n: &str, ty: &str, lower: i64, upper: Option<i64>) -> Member {
    Member::Property {
        name: n.into(),
        description: None,
        type_name: ty.into(),
        lower,
        upper,
        ordered: upper.is_none(),
        nonunique: false,
        composite: false,
        initial: None,
    }
}

/// A depot: an enumeration, a class with an operation, an active class
/// that accepts a signal.
fn depot() -> Namespace {
    let stock = Expression::PropertyAccess {
        target: Box::new(Expression::ThisExpression),
        property: "stock".into(),
    };
    let take = Member::Operation {
        name: "take".into(),
        description: Some("Takes the amount if the stock holds it.".into()),
        parameters: vec![Parameter {
            named_kind: None,
            sensitivity: None,
            name: "amount".into(),
            direction: Direction::In,
            type_name: "Integer".into(),
            lower: 1,
            upper: Some(1),
        }],
        result_type: Some("Boolean".into()),
        result_optional: false,
        result_many: false,
        r#abstract: false,
        body: vec![
            Statement::IfStatement {
                clauses: vec![Statement::IfClause {
                    condition: Expression::Binary {
                        operator: BinaryOperator::Less,
                        left: Box::new(stock.clone()),
                        right: Box::new(name("amount")),
                    },
                    statements: vec![Statement::ReturnStatement {
                        value: Some(Expression::BooleanLiteral { value: false }),
                    }],
                }],
                r#final: vec![],
            },
            Statement::ExpressionStatement {
                expression: Expression::Assignment {
                    target: Box::new(stock.clone()),
                    value: Box::new(Expression::Binary {
                        operator: BinaryOperator::Minus,
                        left: Box::new(stock),
                        right: Box::new(name("amount")),
                    }),
                },
            },
            Statement::ReturnStatement {
                value: Some(Expression::BooleanLiteral { value: true }),
            },
        ],
    };
    let unit = |n: &str, kind| Unit {
        name: n.into(),
        kind,
        description: None,
        specializes: vec![],
        r#abstract: false,
        literals: vec![],
        members: vec![],
        behaviour: vec![],
    };
    Namespace {
        name: "Depot".into(),
        units: vec![
            Unit {
                literals: vec!["Open".into(), "Closed".into()],
                ..unit("Mode", UnitKind::EnumerationUnit)
            },
            Unit {
                description: Some("A store of parts.".into()),
                members: vec![
                    property("stock", "Integer", 1, Some(1)),
                    property("labels", "String", 0, None),
                    take,
                ],
                ..unit("Store", UnitKind::ClassUnit)
            },
            Unit {
                members: vec![Member::Reception {
                    name: "Close".into(),
                    description: None,
                    signal: "Close".into(),
                    parameters: vec![],
                }],
                behaviour: vec![Statement::AcceptStatement {
                    clauses: vec![Statement::AcceptClause {
                        variable: "c".into(),
                        signal: "Close".into(),
                        statements: vec![Statement::BreakStatement],
                    }],
                }],
                specializes: vec!["Store".into()],
                ..unit("Gate", UnitKind::ActiveClassUnit)
            },
        ],
    }
}

const EXPECTED: &str = r#"package Depot {
  public enum Mode {
    Open, Closed
  }
  /** A store of parts. */
  public class Store {
    public stock : Integer[1..1];
    public labels : String[0..*] ordered;
    /** Takes the amount if the stock holds it. */
    public take(in amount : Integer[1..1]) : Boolean {
      if (this.stock < amount) {
        return false;
      }
      this.stock = this.stock - amount;
      return true;
    }
  }
  public active class Gate specializes Store {
    public receive signal Close {
    }
  } do {
    accept (c : Close) {
      break;
    }
  }
}
"#;

#[test]
fn a_model_of_alf_prints_from_the_printing_grammar() {
    let value = serde_json::to_value(depot()).unwrap();
    let text = print(&grammar("alf.print.ebnf"), "namespace", &value).unwrap();
    assert_eq!(text, EXPECTED);
}

#[test]
fn what_is_printed_reads_back_with_alfs_grammar() {
    let language = grammar("alf.ebnf");
    recognize(&language, "namespace", EXPECTED).unwrap();
    // And the recognizer refuses what is not Alf.
    let broken = EXPECTED.replace("return true;", "return true");
    assert!(recognize(&language, "namespace", &broken).is_err());
}

fn alf_metamodel() -> tuml::ir::Model {
    tuml::tuml::parse(&std::fs::read_to_string(format!("{ROOT}/model/self/alf.tuml")).unwrap())
        .unwrap()
}

#[test]
fn the_mapping_names_attributes_of_the_metamodel() {
    use tuml::grammar::mapping::check;
    let m = alf_metamodel();
    let findings = check(&grammar("alf.print.ebnf"), &m);
    let messages: Vec<String> = findings
        .iter()
        .map(|f| format!("{}: {}", f.rule, f.message))
        .collect();
    assert!(findings.iter().all(|f| !f.error), "{messages:#?}");
    // Every class, kind and value of Alf's metamodel has an alternative.
    assert!(messages.is_empty(), "{messages:#?}");

    let text = std::fs::read_to_string(format!("{ROOT}/model/grammar/alf.print.ebnf")).unwrap();
    for (from, to, expected) in [
        (
            "typeName=NAME multiplicity",
            "typName=NAME multiplicity",
            "a Property has no attribute typName",
        ),
        (
            "{ members+=member }",
            "{ members=member }",
            "Unit.members is a list: write +=",
        ),
        (
            "#Plus \"+\"",
            "#Plu \"+\"",
            "#Plu is no kind or value of BinaryOperator",
        ),
        (
            "value=expression \";\"",
            "value=NAME \";\"",
            "LocalName.value holds Expression, which this term does not print",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let broken = parse_ebnf("broken", &text.replacen(from, to, 1)).unwrap();
        let found: Vec<String> = check(&broken, &m)
            .into_iter()
            .filter(|f| f.error)
            .map(|f| f.message)
            .collect();
        assert!(
            found.iter().any(|f| f == expected),
            "{expected:?} not in {found:#?}"
        );
    }
}
