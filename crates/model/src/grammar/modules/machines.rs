//! Rules and state machines: states, triggers, transitions, effects.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "machines",
        uses: &[
            "name",
            "value",
            "small_article",
            "condition",
            "description",
            "othernames",
            "decimal_measure",
            "typename",
            "range",
        ],
        rules: vec![
            (
                "fix_effect",
                seq(vec![
                    lit("set"),
                    lit("the"),
                    r("name"),
                    lit("to"),
                    r("value"),
                ]),
            ),
            (
                "rule",
                seq(vec![
                    lit("Rule"),
                    r("STRING"),
                    lit("for"),
                    r("small_article"),
                    r("UPPER"),
                    // Values from outside the object (step 28c).
                    opt(seq(vec![
                        lit("with"),
                        r("parameter"),
                        star(seq(vec![lit("and"), r("parameter")])),
                    ])),
                    lit(":"),
                    r("condition"),
                    lit("."),
                    d(),
                ]),
            ),
            (
                "statemachine",
                seq(vec![r("machine_head"), r("states"), star(r("transition"))]),
            ),
            (
                "machine_head",
                seq(vec![
                    phrase("State machine"),
                    r("UPPER"),
                    lit("for"),
                    r("small_article"),
                    r("UPPER"),
                    lit(":"),
                    d(),
                ]),
            ),
            (
                "states",
                seq(vec![
                    phrase("- states :"),
                    alt(vec![
                        seq(vec![r("state"), star(seq(vec![lit(","), r("state")]))]),
                        plus(seq(vec![lit("-"), r("state"), d()])),
                    ]),
                ]),
            ),
            (
                "state",
                seq(vec![
                    r("UPPER"),
                    opt(seq(vec![
                        lit("("),
                        alt(vec![
                            seq(vec![
                                alt(vec![
                                    seq(vec![lit("initial"), opt(phrase("and final"))]),
                                    lit("final"),
                                ]),
                                opt(seq(vec![lit(","), r("othernames")])),
                            ]),
                            // `Running (also called Active)` (step 37a).
                            r("othernames"),
                        ]),
                        lit(")"),
                    ])),
                ]),
            ),
            (
                "trigger",
                alt(vec![
                    seq(vec![lit("on"), r("name")]),
                    seq(vec![lit("after"), r("duration")]),
                ]),
            ),
            (
                "duration",
                seq(vec![
                    r("NUMBER"),
                    alt(crate::tuml::names::UNITS
                        .iter()
                        .flat_map(|(one, many, _)| [lit(one), lit(many)])
                        .collect()),
                ]),
            ),
            (
                "transition",
                seq(vec![
                    lit("-"),
                    alt(vec![
                        seq(vec![
                            lit("on"),
                            r("name"),
                            opt(seq(vec![
                                lit("with"),
                                r("parameter"),
                                star(seq(vec![lit("and"), r("parameter")])),
                            ])),
                        ]),
                        seq(vec![lit("after"), r("duration")]),
                    ]),
                    lit(","),
                    r("UPPER"),
                    lit("becomes"),
                    r("UPPER"),
                    opt(seq(vec![lit("if"), r("condition")])),
                    opt(seq(vec![
                        lit(","),
                        lit("then"),
                        r("effect"),
                        star(seq(vec![lit("and"), r("effect")])),
                    ])),
                    opt(seq(vec![lit(","), lit("afterwards"), r("condition")])),
                    d(),
                ]),
            ),
            (
                "parameter",
                seq(vec![
                    r("name"),
                    lit("("),
                    alt(vec![r("decimal_measure"), r("typename")]),
                    opt(r("range")),
                    lit(")"),
                ]),
            ),
            (
                "effect",
                alt(vec![
                    seq(vec![
                        lit("set"),
                        lit("the"),
                        r("name"),
                        lit("to"),
                        // A call that does not refuse is a value (`the result
                        // of …`), which the parser reads as the call: written
                        // once, so the grammar has one derivation of it.
                        alt(vec![r("value"), r("call")]),
                    ]),
                    seq(vec![
                        lit("add"),
                        r("value"),
                        lit("to"),
                        lit("the"),
                        r("name"),
                    ]),
                    seq(vec![lit("clear"), lit("the"), r("name")]),
                ]),
            ),
            ("call", seq(vec![r("result"), phrase("or refuse")])),
            // A call of an operation: a value, or an effect that may refuse.
            (
                "result",
                seq(vec![
                    phrase("the result of"),
                    r("name"),
                    opt(seq(vec![
                        lit("with"),
                        lit("("),
                        r("value"),
                        star(seq(vec![lit(","), r("value")])),
                        lit(")"),
                    ])),
                ]),
            ),
        ],
    }
}
