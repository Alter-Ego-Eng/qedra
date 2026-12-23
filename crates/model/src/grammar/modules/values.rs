//! Values: arithmetic with its precedence levels, positions, conditional values, names. A value is written in words or as a formula (`formulas.rs`, step 57).

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "values",
        uses: &["unit", "result", "relative", "condition", "formula"],
        rules: vec![
            (
                "value",
                alt(vec![
                    seq(vec![
                        r("term"),
                        star(seq(vec![
                            alt(vec![lit("plus"), lit("minus"), phrase("followed by")]),
                            r("term"),
                        ])),
                    ]),
                    r("formula"),
                ]),
            ),
            (
                "term",
                seq(vec![r("power"), star(seq(vec![lit("times"), r("factor")]))]),
            ),
            // `2 to the power of the bits` (step 28c): the base 2 only.
            (
                "power",
                seq(vec![
                    r("factor"),
                    opt(seq(vec![phrase("to the power of"), r("factor")])),
                    // A measure converted to another unit of its quantity.
                    opt(seq(vec![lit("in"), r("unit")])),
                ]),
            ),
            (
                "factor",
                alt(vec![
                    // `1.8 square metres`: a number with its unit (step 49).
                    seq(vec![r("NUMBER"), opt(r("unit"))]),
                    r("STRING"),
                    lit("true"),
                    lit("false"),
                    seq(vec![lit("negative"), r("factor")]),
                    r("UPPER"),
                    seq(vec![phrase("the number of the"), r("name")]),
                    seq(vec![phrase("the sum of the"), r("name")]),
                    seq(vec![phrase("the largest of the"), r("name")]),
                    seq(vec![phrase("the smallest of the"), r("name")]),
                    // The ends of a list (step 27).
                    seq(vec![phrase("the first of the"), r("name")]),
                    seq(vec![phrase("the last of the"), r("name")]),
                    seq(vec![phrase("the length of"), r("factor")]),
                    // Texts made from texts (step 35e).
                    seq(vec![phrase("the lowercase of"), r("factor")]),
                    seq(vec![
                        phrase("the character"),
                        r("position"),
                        lit("of"),
                        r("factor"),
                    ]),
                    seq(vec![
                        phrase("the characters"),
                        r("position"),
                        lit("to"),
                        r("position"),
                        lit("of"),
                        r("factor"),
                    ]),
                    // A library operation that never refuses (step 35d).
                    r("result"),
                    // `the source of the transition`: an attribute of an object.
                    seq(vec![lit("the"), r("name"), lit("of"), r("factor")]),
                    seq(vec![lit("the"), r("name"), opt(phrase("before the event"))]),
                    seq(vec![lit("the"), r("name"), r("relative")]),
                    // The element of the innermost quantifier, else the object.
                    seq(vec![lit("its"), r("name")]),
                    seq(vec![lit("("), r("value"), opt(r("cases")), lit(")")]),
                    // A value computed in rounds (step 35c).
                    seq(vec![
                        lit("("),
                        phrase("starting at"),
                        r("value"),
                        lit(","),
                        lit("the"),
                        r("name"),
                        lit("becomes"),
                        r("value"),
                        lit("until"),
                        r("condition"),
                        lit(","),
                        phrase("at most"),
                        r("NUMBER"),
                        lit("times"),
                        lit(")"),
                    ]),
                    // A text made character by character (step 35e).
                    seq(vec![
                        lit("("),
                        phrase("the concatenation"),
                        lit(","),
                        phrase("for each character"),
                        r("name"),
                        phrase("at position"),
                        r("name"),
                        lit("of"),
                        r("factor"),
                        lit(","),
                        lit("of"),
                        r("value"),
                        lit(")"),
                    ]),
                    // A sum over a list (step 35c).
                    seq(vec![
                        lit("("),
                        lit("the"),
                        lit("sum"),
                        lit(","),
                        phrase("for each"),
                        r("name"),
                        phrase("of the"),
                        r("name"),
                        lit(","),
                        lit("of"),
                        r("value"),
                        lit(")"),
                    ]),
                ]),
            ),
            // A position in a text (step 35e): `of` follows it.
            (
                "position",
                alt(vec![
                    r("NUMBER"),
                    seq(vec![lit("("), r("value"), lit(")")]),
                    seq(vec![lit("the"), r("name")]),
                ]),
            ),
            // A conditional value: `(5 if …, 2 if …, otherwise 0)`.
            (
                "cases",
                seq(vec![
                    lit("if"),
                    r("condition"),
                    lit(","),
                    star(seq(vec![r("value"), lit("if"), r("condition"), lit(",")])),
                    lit("otherwise"),
                    r("value"),
                ]),
            ),
            ("name", plus(r("LOWER"))),
        ],
    }
}
