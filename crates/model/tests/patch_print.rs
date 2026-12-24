//! Patches printed from their printing grammar (step 56a):
//! `model/grammar/patch.print.ebnf`, compiled by the self cartridge, writes
//! the head of a patch and its operations around declarations the model's
//! printer wrote.

use tuml::patch_printer::print;
use tuml::patches::{Operation, Patch};

fn patch(operations: Vec<Operation>) -> Patch {
    Patch {
        model: "Shop".into(),
        version: 2,
        description: None,
        operations,
    }
}

#[test]
fn every_operation_is_written_as_patches_are() {
    let text = print(&patch(vec![
        Operation::Replacement {
            declarations: vec![
                "A Customer has:\n  - name: text".into(),
                "A Status is one of: Open, Closed.".into(),
            ],
        },
        Operation::Removal {
            what: Some("operation".into()),
            name: "parse level".into(),
        },
        Operation::Removal {
            what: None,
            name: "Basket".into(),
        },
        Operation::RemovalOfItems {
            target: "an Order".into(),
            items: vec!["note".into(), "Delivered".into()],
        },
        Operation::Use {
            models: vec!["House".into(), "Money".into(), "Payments".into()],
        },
        Operation::Move {
            names: vec!["State".into(), "Transition".into()],
            destination: "Machines".into(),
            description: Some("The state machines.".into()),
        },
    ]))
    .unwrap();
    assert_eq!(
        text,
        "Patch for Shop, version 2.\n\
         \n\
         Replace:\n  A Customer has:\n    - name: text\n\n  A Status is one of: Open, Closed.\n\
         \n\
         Remove operation parse level.\n\
         \n\
         Remove Basket.\n\
         \n\
         Remove from an Order:\n  - note\n  - Delivered\n\
         \n\
         Use House, Money and Payments.\n\
         \n\
         Move State and Transition to Machines.\n> The state machines.\n"
    );
}

#[test]
fn a_printed_patch_applies() {
    let model = "Model Shop, version 2.\n\nA Customer has:\n  - name: text\n";
    let text = print(&patch(vec![
        Operation::Replacement {
            declarations: vec!["A Customer has:\n  - name: text\n  - email: text".into()],
        },
        Operation::Addition {
            declarations: vec!["A Status is one of: Open, Closed.".into()],
        },
    ]))
    .unwrap();
    let applied = tuml::tuml::apply(model, &text).unwrap();
    let printed = tuml::tuml::print(&applied).unwrap();
    assert!(printed.contains("  - email: text\n"), "{printed}");
    assert!(
        printed.contains("A Status is one of: Open, Closed."),
        "{printed}"
    );
}

#[test]
fn a_list_of_declarations_cannot_be_empty() {
    assert!(
        print(&patch(vec![Operation::Addition {
            declarations: vec![]
        }]))
        .is_none()
    );
}
