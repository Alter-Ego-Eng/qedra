//! Markdown presentation is layout: a decorated model is the same model, the
//! printer removes the decoration, and malformed markup is an error at the
//! right position.

use tuml::ir::Expr;

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

const DECORATED: &str = r#"# Model **Shop**, version 1.

## A **Currency** is one of: `EUR`, `USD`.

A **Customer** has:
* *name*: text of at most 200 characters
* *email*: text of at most 254 characters
* **blocked**: boolean, initially false
  > A blocked customer cannot place orders.
* *credit limit*: decimal, initially 1000
  > The most the customer's orders may be worth together.
* **order limit**: integer from 0 to 100, initially 20
  > The most orders the customer may have.

Rule "within order limit" for a **Customer**:
  the *number* of the **orders** is at most the order limit.
> A customer has no more orders than their limit, checked again when an order is added or moved.

Rule "within total credit" for a **Customer**:
  (the *sum*, for each `order` of the **orders**, of the total of the order) is at most the credit limit.
> The orders of a customer are worth no more than their credit limit together, checked again when an order is added, changed or moved.

### An **Order** has:
  - **total**: decimal
  - **item count**: integer
  - __paid amount__: decimal
  - currency: `Currency`

Rule "non negative total" for an **Order**:
  the **total** is *at least* 0.

Rule "within credit" for an **Order**:
  the total is *at most* the **credit limit** of the `customer`.
> An order is worth no more than its customer's credit limit, checked again when the limit changes.

State machine **Lifecycle** for an Order:
  - states: **Draft** (initial), Placed, Paid, Delivered (final), Cancelled (final)
  - on **place**, Draft becomes Placed if the ***item count*** is greater than 0 and the *blocked* of the **customer** is equal to false
  - on pay with amount (decimal), Placed becomes Paid if the amount is equal to the total, then set the paid amount to the amount
  - on deliver, Paid becomes Delivered
  - on cancel, Draft becomes Cancelled
  - on cancel, Placed becomes Cancelled

Association `Places`:
  - customer: Customer
  - orders: list of **Order**

Query **large orders** with minimum (decimal):
  each Order such that the *total* is *at least* the minimum.
> The orders worth at least the minimum, for follow-up by sales.

Query currencies in use:
  the **distinct** currency of each Order.
> The currencies customers have ordered in, each once.

Query **orders of blocked customers**:
  each Order such that the *blocked* of the customer is equal to true.
> The orders whose customer is blocked, for follow-up by support.
"#;

#[test]
fn a_decorated_model_is_the_same_model() {
    let plain = tuml::parse(&read("model/domain/shop.tuml")).unwrap();
    let decorated = tuml::parse(DECORATED).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(decorated, plain);
}

#[test]
fn the_printer_removes_the_decoration() {
    let decorated = tuml::parse(DECORATED).unwrap();
    assert_eq!(
        tuml::print(&decorated).unwrap(),
        read("model/domain/shop.tuml")
    );
}

#[test]
fn text_in_quotes_is_literal() {
    let m = tuml::parse(
        "Model M, version 1.\n\nA Customer has:\n  - name: text\n\n\
         Rule \"no stars\" for a Customer:\n  the name is not equal to \"**vip** _x_\".\n",
    )
    .unwrap();
    let Expr::Binary { rhs, .. } = &m.classes[0].invariants[0].expr else {
        panic!()
    };
    assert_eq!(
        **rhs,
        Expr::StringLit {
            value: "**vip** _x_".into()
        }
    );
}

#[test]
fn decorated_patches_apply() {
    let patch = "# Patch for **Shop**, version 1.\n\n## Add:\n  An **Order** has:\n    * **discount**: decimal\n\nRemove from a Customer:\n  - *email*\n";
    let m = tuml::apply(&read("model/domain/shop.tuml"), patch).unwrap_or_else(|e| panic!("{e}"));
    let order = m.classes.iter().find(|c| c.name == "Order").unwrap();
    let names: Vec<_> = order.attrs.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        ["total", "itemCount", "paidAmount", "currency", "discount"]
    );
    let customer = m.classes.iter().find(|c| c.name == "Customer").unwrap();
    assert_eq!(customer.attrs.len(), 4);
}

fn error(text: &str) -> String {
    let model = format!("Model M, version 1.\n\n{text}");
    tuml::parse(&model).unwrap_err().to_string()
}

#[test]
fn markup_inside_a_word_is_an_error() {
    assert_eq!(
        error("An Order has:\n  - item_count: integer\n"),
        "line 4, column 9: \"_\" inside a word: names are lowercase words separated by spaces, and emphasis goes around whole words"
    );
    assert_eq!(
        error("An Or**der has:\n  - total: integer\n"),
        "line 3, column 6: \"**\" inside a word: names are lowercase words separated by spaces, and emphasis goes around whole words"
    );
}

#[test]
fn unbalanced_markup_is_an_error() {
    assert_eq!(
        error("A **Customer has:\n  - name: text\n"),
        "line 3, column 3: \"**\" is not closed on this line"
    );
    assert_eq!(
        error("A **Customer* has:\n  - name: text\n"),
        "line 3, column 13: \"*\" closes nothing here: \"**\" is open"
    );
    assert_eq!(
        error("A Customer** has:\n  - name: text\n"),
        "line 3, column 11: \"**\" closes nothing: it was never opened"
    );
}

#[test]
fn stray_and_unknown_markers_are_errors() {
    assert_eq!(
        error("A Customer ** has:\n  - name: text\n"),
        "line 3, column 12: \"**\" must be next to the words it emphasises"
    );
    assert_eq!(
        error("A ****Customer**** has:\n  - name: text\n"),
        "line 3, column 3: \"****\" is not emphasis (use *, **, ***, _, __ or `)"
    );
    // A heading's text is model text: a free title would be lost by `qed fmt`.
    assert_eq!(
        error("## Customers\n"),
        "line 3, column 4: expected a declaration (\"A\", \"An\", \"Rule\", \"Preference\", \"State machine\", \"Association\", \"Operation\", \"Query\", \"Requirement\", \"Scenario\", \"Examples\" or \"The\"), found \"Customers\""
    );
    assert_eq!(
        error("####### Customers\n"),
        "line 3, column 1: a heading is 1 to 6 \"#\" followed by a space"
    );
    assert_eq!(
        error("A Customer has: #name\n"),
        "line 3, column 17: unexpected character '#'"
    );
}

#[test]
fn positions_after_markup_refer_to_the_original_text() {
    // "discount" starts at column 9 of the decorated line, after "  the **".
    assert_eq!(
        error(
            "An Order has:\n  - total: decimal\n\nRule \"r\" for an Order:\n  the **discount** is at least 0.\n"
        ),
        "line 7, column 9: Order has no attribute \"discount\""
    );
}
