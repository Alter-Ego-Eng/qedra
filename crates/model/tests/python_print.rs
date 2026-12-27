//! What `model/grammar/python.print.ebnf` writes of Python where a layout is
//! chosen: a function whose parameters are given as they are written, an item
//! that gives way to others, an expression that never breaks, an open
//! dictionary, and a regular expression.

use tuml::grammar::printing::parse_ebnf;
use tuml::grammar::unparse;
use serde_json::{Value, json};

fn print(width: i64, items: Value) -> String {
    let text = include_str!("../../../model/grammar/python.print.ebnf");
    let mut grammar = parse_ebnf("python.print", text).unwrap();
    grammar.width = Some(width);
    let module = json!({
        "documentation": null, "future": false, "standard": [], "outside": [],
        "team": [], "inside": [], "items": items,
    });
    unparse::print(&grammar, "module", &module).unwrap()
}

fn line(text: &str) -> Value {
    json!({ "LineItem": { "text": text } })
}

fn name(text: &str) -> Value {
    json!({ "Name": { "text": text } })
}

#[test]
fn a_function_is_on_one_line_or_its_parameters_are() {
    let f = json!([{ "RoutineItem": {
        "name": "path", "parameters": ["shelf: str", "box: str"], "result": "str",
        "documentation": null, "body": [line("return box")],
    }}]);
    assert_eq!(
        print(40, f.clone()),
        "def path(shelf: str, box: str) -> str:\n    return box\n"
    );
    assert_eq!(
        print(30, f.clone()),
        "def path(\n    shelf: str, box: str\n) -> str:\n    return box\n"
    );
    assert_eq!(
        print(20, f),
        "def path(\n    shelf: str,\n    box: str,\n) -> str:\n    return box\n"
    );
}

#[test]
fn an_item_gives_way_to_others_when_it_does_not_fit() {
    let e = json!([{ "EitherItem": {
        "preferred": line("return check(key)"),
        "others": [line("k = check(key)"), line("return k")],
    }}]);
    assert_eq!(print(17, e.clone()), "return check(key)\n");
    assert_eq!(print(16, e), "k = check(key)\nreturn k\n");
}

#[test]
fn a_plain_expression_stays_on_its_line_and_an_open_table_never_does() {
    let assigned = |value: Value| {
        json!([{ "AssignmentItem": {
            "target": "x", "annotation": null, "value": value, "documentation": null,
        }}])
    };
    let call = json!({ "Call": { "function": "f", "arguments": [name("aaaaaaaaaa"), name("b")] }});
    assert_eq!(
        print(12, assigned(json!({ "Plain": { "inner": call } }))),
        "x = f(aaaaaaaaaa, b)\n"
    );
    let pair = json!({ "Pair": {
        "key": { "TupleDisplay": { "items": [name("a"), name("b")] } }, "value": name("c"),
    }});
    assert_eq!(
        print(88, assigned(json!({ "OpenTable": { "entries": [pair] } }))),
        "x = {\n    (a, b): c,\n}\n"
    );
    let pattern = |text: &str| print(88, assigned(json!({ "PatternLiteral": { "text": text } })));
    assert_eq!(pattern("[0-9]+\\."), "x = r\"[0-9]+\\.\"\n");
    assert_eq!(pattern("a\"\\"), "x = 'a\"\\\\'\n");
    let set = |items: &[&str]| {
        let items: Vec<Value> = items.iter().map(|i| name(i)).collect();
        assigned(json!({ "SetDisplay": { "items": items } }))
    };
    assert_eq!(print(9, set(&["a", "b"])), "x = {\n    a,\n    b,\n}\n");
    assert_eq!(print(10, set(&["a", "b"])), "x = {a, b}\n");
}
