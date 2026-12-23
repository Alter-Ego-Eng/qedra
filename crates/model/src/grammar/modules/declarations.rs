//! Declarations: what a model is made of, uses, libraries, queries, requirements, bridges.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "declarations",
        uses: &[
            "name",
            "enumeration",
            "class",
            "rule",
            "derived",
            "statemachine",
            "association",
            "instance",
            "preference",
            "parameter",
            "trigger",
            "condition",
            "value",
            "decimal_measure",
            "typename",
            "range",
        ],
        rules: vec![
            ("description", plus(r("DESCLINE"))),
            (
                "uses",
                seq(vec![
                    lit("uses"),
                    alt(vec![
                        seq(vec![
                            r("UPPER"),
                            star(seq(vec![alt(vec![lit(","), lit("and")]), r("UPPER")])),
                            opt(seq(vec![lit("and"), r("libraries")])),
                        ]),
                        r("libraries"),
                    ]),
                ]),
            ),
            (
                "libraries",
                seq(vec![
                    lit("the"),
                    alt(vec![lit("library"), lit("libraries")]),
                    r("UPPER"),
                    star(seq(vec![alt(vec![lit(","), lit("and")]), r("UPPER")])),
                ]),
            ),
            (
                "code_element",
                seq(vec![
                    alt(vec![
                        // `An Attribute is defined in Qed.`: a type of another
                        // model, named before it is known (step 32a).
                        seq(vec![
                            r("article"),
                            r("UPPER"),
                            phrase("is defined in"),
                            r("UPPER"),
                            lit("."),
                        ]),
                        seq(vec![
                            r("article"),
                            alt(vec![r("UPPER"), r("STRING")]),
                            phrase("is defined in code ."),
                        ]),
                        seq(vec![
                            lit("Operation"),
                            alt(vec![r("name"), r("STRING")]),
                            phrase("is defined in code ."),
                        ]),
                    ]),
                    d(),
                ]),
            ),
            (
                "declaration",
                alt(vec![
                    r("enumeration"),
                    r("class"),
                    r("rule"),
                    r("derived"),
                    r("statemachine"),
                    r("association"),
                    r("bridge"),
                    r("query"),
                    r("requirement"),
                    r("code_element"),
                    r("instance"),
                    r("preference"),
                ]),
            ),
            (
                "query",
                seq(vec![
                    lit("Query"),
                    r("name"),
                    opt(seq(vec![lit("for"), r("small_article"), r("UPPER")])),
                    opt(seq(vec![
                        lit("with"),
                        r("parameter"),
                        star(seq(vec![lit("and"), r("parameter")])),
                    ])),
                    lit(":"),
                    r("selection"),
                    lit("."),
                    d(),
                ]),
            ),
            (
                "requirement",
                seq(vec![
                    lit("Requirement"),
                    r("STRING"),
                    opt(seq(vec![lit("for"), r("small_article"), r("UPPER")])),
                    r("requirement_rest"),
                ]),
            ),
            (
                "requirement_rest",
                seq(vec![
                    opt(seq(vec![
                        lit(","),
                        lit("refining"),
                        r("STRING"),
                        star(seq(vec![lit("and"), r("STRING")])),
                    ])),
                    alt(vec![
                        seq(vec![lit("."), d()]),
                        seq(vec![
                            lit(":"),
                            d(),
                            plus(seq(vec![lit("-"), r("trace_item")])),
                        ]),
                    ]),
                ]),
            ),
            (
                "trace_item",
                alt(vec![
                    seq(vec![lit("Rule"), r("STRING")]),
                    seq(vec![phrase("State machine"), r("UPPER")]),
                    seq(vec![lit("state"), r("UPPER")]),
                    seq(vec![
                        r("trigger"),
                        lit(","),
                        r("UPPER"),
                        lit("becomes"),
                        r("UPPER"),
                    ]),
                    seq(vec![lit("operation"), r("name")]),
                    seq(vec![lit("query"), r("name")]),
                    seq(vec![lit("the"), r("name")]),
                    r("UPPER"),
                ]),
            ),
            (
                "selection",
                seq(vec![
                    opt(seq(vec![
                        lit("the"),
                        opt(lit("distinct")),
                        r("name"),
                        lit("of"),
                    ])),
                    lit("each"),
                    alt(vec![
                        // `each Part reachable through the components` (step 35d).
                        seq(vec![
                            r("UPPER"),
                            opt(seq(vec![phrase("reachable through the"), r("name")])),
                        ]),
                        seq(vec![r("name"), lit("of"), lit("the"), r("name")]),
                    ]),
                    opt(seq(vec![phrase("such that"), r("condition")])),
                    // `, ordered by the total, highest first` (step 27).
                    opt(seq(vec![
                        lit(","),
                        phrase("ordered by the"),
                        r("name"),
                        opt(seq(vec![lit(","), phrase("highest first")])),
                    ])),
                ]),
            ),
            (
                "bridge",
                seq(vec![
                    lit("Operation"),
                    r("name"),
                    // An operation of a class (step 35d).
                    opt(seq(vec![lit("for"), r("small_article"), r("UPPER")])),
                    opt(seq(vec![
                        lit("with"),
                        r("bridge_parameter"),
                        star(seq(vec![lit("and"), r("bridge_parameter")])),
                    ])),
                    lit("gives"),
                    r("bridge_type"),
                    opt(phrase("or refuses")),
                    r("bridge_end"),
                ]),
            ),
            (
                "bridge_end",
                alt(vec![
                    seq(vec![lit("."), d()]),
                    // `, decreasing the n:`: a body calling the operation itself.
                    seq(vec![
                        opt(seq(vec![lit(","), phrase("decreasing the"), r("name")])),
                        lit(":"),
                        d(),
                        plus(r("case")),
                    ]),
                ]),
            ),
            (
                "case",
                seq(vec![
                    lit("-"),
                    alt(vec![lit("refuses"), r("value")]),
                    alt(vec![
                        lit("otherwise"),
                        seq(vec![
                            lit("if"),
                            alt(vec![
                                // `if the e is a Binary [and …]`: the kind of the
                                // object the operation decreases (step 35e).
                                seq(vec![
                                    r("kind_test"),
                                    opt(seq(vec![lit("and"), r("condition")])),
                                ]),
                                r("condition"),
                            ]),
                        ]),
                    ]),
                ]),
            ),
            (
                "kind_test",
                seq(vec![
                    lit("the"),
                    r("name"),
                    lit("is"),
                    r("small_article"),
                    r("UPPER"),
                ]),
            ),
            (
                "bridge_parameter",
                seq(vec![r("name"), lit("("), r("bridge_type"), lit(")")]),
            ),
            (
                "bridge_type",
                seq(vec![
                    opt(seq(vec![phrase("list of at most"), r("NUMBER")])),
                    alt(vec![r("decimal_measure"), r("typename")]),
                    opt(r("range")),
                ]),
            ),
            ("article", alt(vec![lit("A"), lit("An")])),
            ("small_article", alt(vec![lit("a"), lit("an")])),
        ],
    }
}
