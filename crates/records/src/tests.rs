//! The exchange files of `examples/exchange`, read and edited.

use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use qed_model::grammar::printing::parse_ebnf;

const GRAMMAR: &str = include_str!("../../../examples/exchange/grammars/catalogue.print.ebnf");
const STOCK: &str = include_str!("../../../examples/exchange/data/stock.cat");

fn metamodel() -> Model {
    qed_model::tuml::parse(include_str!(
        "../../../examples/exchange/metamodels/catalogue.tuml"
    ))
    .unwrap()
}

fn reader() -> Arc<Reader> {
    let g = parse_ebnf("catalogue.print", GRAMMAR).unwrap();
    assert_eq!(
        parse_ebnf(
            "catalogue.print",
            &qed_model::grammar::printing::to_ebnf(&g)
        )
        .unwrap(),
        g
    );
    Reader::new(&g, &metamodel()).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn stock() -> Document {
    reader().read(STOCK).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn edits(v: Value) -> Edits {
    serde_json::from_value(v).unwrap()
}

fn edited(v: Value) -> Edited {
    stock().edit(&edits(v)).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn refused(v: Value) -> Vec<String> {
    stock().edit(&edits(v)).unwrap_err()
}

/// The lines that differ, the old and the new.
fn differing(new: &str) -> Vec<(String, String)> {
    assert_eq!(STOCK.lines().count(), new.lines().count());
    STOCK
        .lines()
        .zip(new.lines())
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn a_text_is_read_into_instances() {
    let d = stock();
    assert_eq!(d.len(), 12);
    let r = |id: &str| d.record(d.find(id).unwrap());
    assert_eq!(
        r("#2"),
        json!({"Supplier": {"number": "#2", "key": "g-07", "name": "Glaze; colours", "city": null}})
    );
    assert_eq!(
        r("#21"),
        json!({"Product": {"number": "#21", "key": "p-bowl", "name": "Sugar bowl", "price": null,
            "computed": true, "supplier": "#2", "parts": ["#10", "#12"], "labels": []}})
    );
    assert_eq!(
        r("#10")["Part"]["size"],
        json!({"width": 120, "height": 120, "depth": 30})
    );
    assert_eq!(
        r("#31"),
        json!({"Other": {"number": "#31", "type": "SHELF_PLAN", "content": "((#20, #21), $, {row: #32})"}})
    );
    // The whole as JSON is an instance of the metamodel, byte for byte in
    // its canonical form, and as one value it says the same.
    let mut json = Vec::new();
    d.write_json(&mut json).unwrap();
    let whole: Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(whole, d.value());
    assert_eq!(whole["title"], "Ada's stock");
    let m = metamodel();
    assert_eq!(
        qed_model::conform::Metamodel::new(&m)
            .instance(&whole)
            .unwrap(),
        whole
    );
    assert_eq!(
        String::from_utf8(json).unwrap(),
        qed_model::canonical::to_string(&whole).unwrap()
    );
}

#[test]
fn positions_and_referrers_are_known() {
    let d = stock();
    let (n, places) = (d.find("#22").unwrap(), d.places());
    assert_eq!((d.place(n), places[n]), ((16, 2), (16, 2)));
    assert!(d.text()[d.span(n)].starts_with("#22 = PRODUCT ("));
    let who: Vec<(&str, Option<&str>)> = d
        .referrers(d.find("#21").unwrap())
        .iter()
        .map(|r| (d.id(r.record).unwrap(), r.through))
        .collect();
    // `#21` within a text of #30 is no reference.
    assert_eq!(who, [("#31", None)]);
    let lid = d.referrers(d.find("#10").unwrap());
    assert_eq!(lid.len(), 3);
    assert_eq!(lid[0].through, Some("Product.parts"));
    assert_eq!(d.dangling(5).1, 0);
}

#[test]
fn an_edit_leaves_the_rest_as_it_is() {
    let e = edited(json!({
        "set": {
            "#22": {"name": "Older jug", "price": 300},
            "#21": {"parts": ["#12"]},
        },
        "text": {"title": "Ben's"},
    }));
    let text = e.document.text();
    assert_eq!(
        differing(text),
        [
            (
                "TITLE 'Ada''s stock';".to_string(),
                "TITLE 'Ben''s';".to_string()
            ),
            (
                "#21=PRODUCT('p-bowl','Sugar bowl',*,#2,(#10,#12),());".to_string(),
                "#21=PRODUCT('p-bowl','Sugar bowl',*,#2,(#12),());".to_string()
            ),
            (
                "\t#22 = PRODUCT ( 'p-old' , 'Old jug' , $ , $ , ( ) , ( 'sale' ) ) ;".to_string(),
                "\t#22 = PRODUCT ( 'p-old' , 'Older jug' , 300 , $ , ( ) , ( 'sale' ) ) ;"
                    .to_string()
            ),
        ]
    );
    // Nothing that is said again changes nothing.
    let same = edited(json!({"set": {"#1": {"city": "Oslo"}}}));
    assert_eq!(&**same.document.text(), STOCK);
    assert!(same.changed.is_empty());
}

#[test]
fn a_value_computed_or_absent_is_written_as_the_grammar_says() {
    let e = edited(json!({"set": {
        "#20": {"price": null, "computed": true},
        "#21": {"price": 700, "computed": false},
        "#12": {"size": null},
        "#2": {"city": "Ghent"},
    }}));
    let new: Vec<String> = differing(e.document.text())
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(
        new,
        [
            "#2 = SUPPLIER( 'g-07', 'Glaze; colours', 'Ghent' );   // no city yet",
            "#12=PART('spoon',6,$,$);",
            "#20=PRODUCT('p-tea','Tea pot',*,#1,(#10,#11),('blue','it''s new'));",
            "#21=PRODUCT('p-bowl','Sugar bowl',700,#2,(#10,#12),());",
        ]
    );
}

#[test]
fn records_are_added_with_free_numbers_and_removed_when_nobody_refers_to_them() {
    let e = edited(json!({
        "add": {"records": [
            {"Product": {"number": "?cup", "key": "p-cup", "name": "Cup", "price": 90, "parts": ["?ear"]}},
            {"Part": {"number": "?ear", "name": "ear", "quantity": 1}},
        ]},
        "remove": ["#22", "#30"],
    }));
    let text = e.document.text();
    assert_eq!(e.named["?cup"], "#41");
    assert_eq!(e.named["?ear"], "#42");
    let expected = STOCK
        .replace("\t#22 = PRODUCT ( 'p-old' , 'Old jug' , $ , $ , ( ) , ( 'sale' ) ) ;\n", "")
        .replace(
            "#30=OFFER('spring', #20, (0.9, 'until 1 May; ''maybe'' #21'), .ON.);\n",
            "",
        )
        .replace(
            "// everything\n",
            "// everything\n#41 = PRODUCT('p-cup', 'Cup', 90, $, (#42), ());\n#42 = PART('ear', 1, $, $);\n",
        );
    assert_eq!(**text, *expected);

    assert_eq!(
        refused(json!({"remove": ["#32", "#10"]})),
        [
            "#10 cannot be removed: it is still referred to by #20, #21, #40",
            "#32 cannot be removed: it is still referred to by #31"
        ]
    );
    // Those who referred to it no longer do.
    let e = edited(json!({
        "set": {"#21": {"parts": []}, "#40": {"parts": ["#10"]}},
        "remove": ["#12"],
    }));
    assert_eq!(e.removed, ["#12"]);
}

#[test]
fn a_shared_record_is_copied_for_one_of_those_who_use_it() {
    let e = edited(json!({
        "copy": [{"of": "#10", "as": "?big lid", "set": {"name": "big lid"}, "for": ["#40"]}],
    }));
    let text = e.document.text();
    assert!(
        text.contains("\n#41=PART('big lid',1,250,(120,120,30));\n"),
        "{text}"
    );
    assert!(
        text.contains("(#41,#11,#12),('set')); // everything"),
        "{text}"
    );
    assert!(
        text.contains("#10=PART('lid',1,250,(120,120,30));"),
        "{text}"
    );
    assert_eq!(e.changed, ["#40"]);
}

#[test]
fn what_a_change_reaches_is_told_and_what_nobody_looked_at_too() {
    let e = edited(json!({"set": {"#12": {"quantity": 12}, "#1": {"city": null}}}));
    let reached: Vec<(&str, &str)> = e
        .affected
        .iter()
        .map(|r| (r.id.as_str(), r.to.as_str()))
        .collect();
    assert_eq!(reached, [("#21", "#12"), ("#40", "#12")]);
    // The shelf plan leads to #21, in a part nobody described.
    assert_eq!(e.unknown.len(), 1);
    assert_eq!(
        (e.unknown[0].id.as_str(), &e.unknown[0].through),
        ("#31", &None)
    );
    assert_eq!(e.followed, ["Product.parts"]);
    assert_eq!(
        e.passed_over,
        BTreeMap::from([("Product.supplier".to_string(), 2)])
    );
}

#[test]
fn an_edit_that_breaks_the_records_is_refused() {
    let one = |v: Value| {
        let all = refused(v);
        assert_eq!(all.len(), 1, "{all:?}");
        all[0].clone()
    };
    assert_eq!(one(json!({"set": {"#9": {}}})), "no record is called #9");
    assert_eq!(
        one(json!({"set": {"#20": {"colour": 1}}})),
        "#20: a Product has no attribute `colour`"
    );
    assert_eq!(
        one(json!({"set": {"#20": {"supplier": "#10"}}})),
        "#20 refers to #10, a Part, by Product.supplier"
    );
    assert_eq!(
        one(json!({"set": {"#20": {"supplier": "#99"}}})),
        "#20 refers to #99, which is no record"
    );
    assert_eq!(
        one(json!({"set": {"#20": {"price": "much"}}})),
        "#20: price: expected a whole number, found \"much\""
    );
    assert_eq!(
        one(json!({"add": {"records": [{"Supplier": {"number": "#1", "key": "k", "name": "n"}}]}})),
        "#1 is the identifier of another record"
    );
    assert!(one(json!({"set": {"#1": {"number": "#77"}}})).contains("not changed"));
    // A price and the sign that it is computed: the grammar writes one.
    assert!(one(json!({"set": {"#20": {"computed": true}}})).contains("reads as something else"));
}

#[test]
fn the_same_edits_give_the_same_text() {
    let change = json!({
        "set": {"#20": {"labels": ["x"]}},
        "add": {"records": [{"Part": {"number": "?a", "name": "a", "quantity": 1}}]},
        "copy": [{"of": "#20", "as": "?b"}],
    });
    let once = edited(change.clone());
    let again = edited(change);
    assert_eq!(once.document.text(), again.document.text());
    assert_eq!(once.named, again.named);
}

#[test]
fn a_record_that_does_not_fit_its_kind_is_kept_as_it_is_written() {
    let text = "EXCHANGE 1;\nTITLE 'x';\n#1=PART('a',1,$,$);\n#2=PART('b',one,$,$);\n#3=PART('é', 1 $,$);\n#4=PRODUCT('k','n',1,$,(#1,#2),());\nEND;\n";
    let d = reader().read(text).unwrap();
    assert_eq!(d.len(), 4);
    let told: Vec<(&str, u32, u32, String)> = d
        .misfits()
        .iter()
        .map(|r| {
            let p = d.misfit(*r as usize).unwrap();
            (d.id(*r as usize).unwrap(), p.line, p.column, p.message)
        })
        .collect();
    assert_eq!(
        told,
        [
            (
                "#2",
                4,
                13,
                "expected a word of INTEGER, found \"one\"".into()
            ),
            ("#3", 5, 16, "expected \",\", found \"$\"".into()),
        ]
    );
    assert_eq!(d.misfit(0), None);
    assert_eq!(
        d.record(1),
        json!({"Other": {"number": "#2", "type": "PART", "content": "('b',one,$,$)"}})
    );
    // The rest is edited, and it is not.
    let e = d
        .edit(&edits(json!({"set": {"#1": {"quantity": 2}}})))
        .unwrap();
    assert_eq!(**e.document.text(), *text.replace("'a',1", "'a',2"));
    for change in [
        json!({"set": {"#2": {"content": "('b',1,$,$)"}}}),
        json!({"copy": [{"of": "#2", "as": "?x"}]}),
    ] {
        let why = d.edit(&edits(change)).unwrap_err();
        assert!(
            why[0].starts_with("#2 is kept as it is written and not edited"),
            "{why:?}"
        );
    }
}

#[test]
fn two_records_with_one_number_are_told_and_not_chosen_between() {
    let text = "EXCHANGE 1;\nTITLE 'x';\n#1=PART('a',1,$,$);\n#2=PRODUCT('k','n',1,$,(#1,#3),());\n#1=PART('c',1,$,$);\n#3=PART('d',1,$,$);\nEND;\n";
    let d = reader().read(text).unwrap();
    assert_eq!((d.doubled(), d.find("#1")), (&[2][..], None));
    assert_eq!(d.dangling(5).1, 1);
    let e = d.edit(&edits(
        json!({"set": {"#3": {"quantity": 2}, "#2": {"price": 9}}}),
    ));
    assert_eq!(
        **e.unwrap().document.text(),
        *text.replace("'d',1", "'d',2").replace("'n',1", "'n',9")
    );
    let why = |v: Value| d.edit(&edits(v)).unwrap_err().remove(0);
    let two = "two records are called #1: which one is meant is not guessed";
    assert_eq!(why(json!({"set": {"#1": {"quantity": 2}}})), two);
    assert_eq!(why(json!({"remove": ["#1"]})), two);
    let new = json!({"add": {"records": [{"Part": {"number": "#1", "name": "e", "quantity": 1}}]}});
    assert_eq!(why(new), "#1 is the identifier of another record");
}

#[test]
fn a_text_that_is_no_record_is_told_where_it_is() {
    let text =
        "EXCHANGE 1;\nTITLE 'x';\n#1=PART('a',(1,$,$);\n#2=PART('b',1,$,$);\nPART();\nEND;\n";
    let all = reader().read(text).unwrap_err();
    let told: Vec<(u32, u32, &str)> = all
        .iter()
        .map(|p| (p.line, p.column, p.message.as_str()))
        .collect();
    assert_eq!(told[0], (3, 13, "expected a word of INTEGER, found \"(1\""));
    let open = reader().read("EXCHANGE 1; /* never").unwrap_err();
    assert_eq!(
        (open[0].column, open[0].message.as_str()),
        (13, "a comment is not closed")
    );
    let ends = reader()
        .read("EXCHANGE 1; TITLE 'x'; #1=PART('a',1,$,$);")
        .unwrap_err();
    assert!(
        ends[0].message.ends_with("found the end of the text"),
        "{ends:?}"
    );
}

#[test]
fn a_grammar_that_cannot_decide_is_refused() {
    let m = qed_model::tuml::parse(
        "Model Lists, version 1.\n\nA File has:\n  - names: list of text\n  - last: optional text\n",
    )
    .unwrap();
    let why = |rules: &str| {
        let g = parse_ebnf("t", rules).unwrap();
        match Reader::new(&g, &m) {
            Ok(_) => String::new(),
            Err(e) => e[0].1.clone(),
        }
    };
    assert_eq!(why("file returns File = { names+=WORD } \"end\" ;"), "");
    assert!(why("file returns File = { names+=WORD } last=WORD ;").contains("does not say which"));
    assert!(
        why("file returns File = { names+=WORD } last=NATURAL ;").contains("may be one of NATURAL")
    );
    assert!(why("file returns File = names+=PLACE ;").contains("cannot be read: define it"));
    assert!(
        why("file returns File = names+=WORD | last=WORD ;").contains("same 6 words")
            || !why("file returns File = names+=WORD | last=WORD ;").is_empty()
    );
    // A list ends where a word of the grammar stands.
    let g = parse_ebnf("t", "file returns File = { names+=WORD } \"end\" ;").unwrap();
    let d = Reader::new(&g, &m).unwrap().read("a ending end").unwrap();
    assert_eq!(d.value(), json!({"names": ["a", "ending"], "last": null}));
}

#[test]
fn no_text_and_no_grammar_ends_the_process() {
    let m = qed_model::tuml::parse(
        "Model Trees, version 1.\n\nA Tree has:\n  - branches: list of Tree\n  - rest: optional text\n",
    )
    .unwrap();
    let grammar = |rules: &str| parse_ebnf("t", rules).unwrap();
    let nested = grammar("tree returns Tree = \"<\" { branches+=tree } \">\" ;");
    let reader = Reader::new(&nested, &m).unwrap();
    let e = reader.read("<".repeat(100_000)).unwrap_err();
    assert!(e[0].message.contains("nest more than 200 deep"), "{e:?}");
    let deep = format!("{}{}", "<".repeat(100), ">".repeat(100));
    assert!(reader.read(deep).is_ok());
    // A part nobody described may nest as deep as it likes.
    let kept = grammar("tree returns Tree = rest=ENCLOSED ;");
    let text = format!("{}{}", "(".repeat(100_000), ")".repeat(100_000));
    let d = Reader::new(&kept, &m).unwrap().read(text.as_str()).unwrap();
    assert_eq!(d.value()["rest"], text);
    // Rules that begin with themselves.
    for rules in [
        "tree returns Tree = branches+=tree \">\" ;",
        "tree returns Tree = { [ rest=WORD ] } \"end\" ;",
        "tree returns Tree = tree | \"x\" ;",
    ] {
        assert!(Reader::new(&grammar(rules), &m).is_err(), "{rules}");
    }
}

#[test]
fn new_records_take_the_place_of_those_removed() {
    let small =
        "EXCHANGE 1;\r\nTITLE 'x';\r\n#1=PART('a',1,$,$);\r\n#2=PART('b',1,$,$);\r\nEND;\r\n";
    let d = reader().read(small).unwrap();
    let new = json!({"records": [{"Part": {"number": "?c", "name": "c", "quantity": 1}}]});
    let last = d
        .edit(&edits(json!({"add": new, "remove": ["#2"]})))
        .unwrap();
    assert_eq!(
        **last.document.text(),
        *small.replace("#2=PART('b',1,$,$);", "#3 = PART('c', 1, $, $);")
    );
    let all = d
        .edit(&edits(json!({"add": new, "remove": ["#1", "#2"]})))
        .unwrap();
    assert_eq!(
        &**all.document.text(),
        "EXCHANGE 1;\r\nTITLE 'x';\r\n#3 = PART('c', 1, $, $);\r\nEND;\r\n"
    );
    // In a text with no record at all, after what comes before them.
    let none = reader().read("EXCHANGE 1; TITLE 'x';\nEND;\n").unwrap();
    let one = none.edit(&edits(
        json!({"add": {"records": [{"Part": {"number": "#1", "name": "c", "quantity": 1}}]}}),
    ));
    assert_eq!(
        &**one.unwrap().document.text(),
        "EXCHANGE 1; TITLE 'x';\n#1 = PART('c', 1, $, $);\nEND;\n"
    );
}

#[test]
fn a_reference_that_found_nothing_before_hinders_no_edit() {
    let text = "EXCHANGE 1; TITLE 'x';\n#1=PRODUCT('k','n',1,#9,(),());\nEND;\n";
    let d = reader().read(text).unwrap();
    assert_eq!(d.dangling(5).0[0].id, "#9");
    let change = json!({"set": {"#1": {"price": 2}}, "copy": [{"of": "#1", "as": "?two"}]});
    let e = d.edit(&edits(change)).unwrap();
    // `#9` is not given to another, whom #1 would then refer to.
    assert_eq!(e.named["?two"], "#10");
    assert!(
        e.document
            .text()
            .contains("#1=PRODUCT('k','n',2,#9,(),());\n#10=PRODUCT('k','n',1,#9")
    );
}

#[test]
fn of_a_list_only_the_items_that_differ_are_written_again() {
    let text =
        "EXCHANGE 1; TITLE 'x';\n#1=PRODUCT('k','n',1,$,(),( 'a' ,  'b',/* last */'c'));\nEND;\n";
    let d = reader().read(text).unwrap();
    let to = |labels: &[&str]| {
        let e = d.edit(&edits(json!({"set": {"#1": {"labels": labels}}})));
        e.unwrap().document.text().to_string()
    };
    assert_eq!(to(&["a", "bee", "c"]), text.replace("'b'", "'bee'"));
    assert_eq!(to(&["a"]), text.replace("'a' ,  'b',/* last */'c'", "'a'"));
}
