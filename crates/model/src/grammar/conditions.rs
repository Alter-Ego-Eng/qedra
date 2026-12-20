//! The rules of conditions and values, shared by every grammar.

use super::*;

pub(super) fn condition_rules() -> Vec<(&'static str, G)> {
    vec![
        // The convention that keeps conditions deterministic without
        // parentheses: a quantified clause runs to the end of the condition
        // around it, so it is only ever the last item of an and/or list
        // (`the limit is at least 3 or for each reading of the readings, …`).
        // Written this way, the grammar has one reading where the parser has.
        (
            "condition",
            alt(vec![
                r("quantified"),
                seq(vec![
                    r("clause"),
                    opt(alt(vec![r("and_rest"), r("or_rest")])),
                ]),
            ]),
        ),
        // Left-factored (each choice decided by the next word): FIRST of a
        // clause and of a quantified clause (`for`, `there`) are disjoint.
        (
            "and_rest",
            seq(vec![
                lit("and"),
                alt(vec![
                    r("quantified"),
                    seq(vec![r("clause"), opt(r("and_rest"))]),
                ]),
            ]),
        ),
        (
            "or_rest",
            seq(vec![
                lit("or"),
                alt(vec![
                    r("quantified"),
                    seq(vec![r("clause"), opt(r("or_rest"))]),
                ]),
            ]),
        ),
        (
            "quantified",
            alt(vec![
                seq(vec![
                    phrase("for each"),
                    alt(vec![
                        // The words of a text (28c).
                        seq(vec![
                            lit("word"),
                            r("name"),
                            lit("of"),
                            r("value"),
                            lit(","),
                            r("condition"),
                        ]),
                        seq(vec![
                            r("name"),
                            alt(vec![
                                // Each element with the next (28c).
                                seq(vec![
                                    phrase("and the"),
                                    r("name"),
                                    phrase("of the"),
                                    r("name"),
                                ]),
                                // The list may be left out: the one whose
                                // elements the name names (step 29e).
                                opt(r("which")),
                            ]),
                            lit(","),
                            r("condition"),
                        ]),
                    ]),
                ]),
                seq(vec![
                    phrase("there is"),
                    alt(vec![
                        seq(vec![
                            lit("a"),
                            alt(vec![
                                seq(vec![lit("word"), r("name"), lit("of"), r("value")]),
                                seq(vec![r("name"), opt(r("which"))]),
                            ]),
                        ]),
                        seq(vec![
                            alt(vec![lit("an"), lit("no")]),
                            r("name"),
                            opt(r("which")),
                        ]),
                    ]),
                    phrase("such that"),
                    r("condition"),
                ]),
            ]),
        ),
        // Which elements a quantifier reads: of a list, or those a declared
        // verb relates.
        (
            "which",
            alt(vec![seq(vec![phrase("of the"), r("name")]), r("relative")]),
        ),
        (
            "clause",
            alt(vec![
                // `no two states have the same name` (31a).
                seq(vec![
                    phrase("no two"),
                    r("name"),
                    opt(seq(vec![phrase("such that"), r("condition")])),
                    lit("have"),
                    r("same_key"),
                    star(seq(vec![lit("and"), r("same_key")])),
                ]),
                seq(vec![lit("not"), lit("("), r("condition"), lit(")")]),
                seq(vec![lit("("), r("condition"), lit(")")]),
                r("comparison"),
            ]),
        ),
        (
            "same_key",
            seq(vec![
                phrase("the same"),
                r("name"),
                star(seq(vec![phrase("of the"), r("name")])),
            ]),
        ),
        (
            "comparison",
            alt(vec![
                seq(vec![r("value"), lit("is"), r("relation"), r("value")]),
                // `the upper of the multiplicity is absent`: an optional value.
                seq(vec![
                    r("value"),
                    lit("is"),
                    alt(vec![lit("present"), lit("absent")]),
                ]),
                // `… is reachable from the initial through the transitions
                // from the source to the target`.
                seq(vec![
                    r("value"),
                    phrase("is reachable from"),
                    r("value"),
                    phrase("through the"),
                    r("name"),
                    phrase("from the"),
                    r("name"),
                    phrase("to the"),
                    r("name"),
                ]),
                seq(vec![r("value"), lit("contains"), r("value")]),
                // `the name starts with a capital letter`.
                seq(vec![
                    r("value"),
                    phrase("starts with"),
                    alt(vec![lit("a"), lit("an")]),
                    alt(vec![lit("capital"), lit("lowercase")]),
                    lit("letter"),
                ]),
                seq(vec![r("value"), phrase("starts with a digit")]),
                seq(vec![r("value"), phrase("has only letters and digits")]),
                // `the ids of the enums followed by the ids of the literals of
                // the enums are distinct` (step 28c).
                seq(vec![r("value"), phrase("are distinct")]),
                // An accepted phrase for a comparison (`does not exceed`).
                seq(vec![r("value"), r("accepted"), r("value")]),
                // Compact comparisons (step 29e).
                seq(vec![
                    r("value"),
                    lit("is"),
                    opt(lit("not")),
                    lit("between"),
                    r("value"),
                    lit("and"),
                    r("value"),
                ]),
                seq(vec![
                    r("value"),
                    lit("is"),
                    opt(lit("not")),
                    alt(vec![lit("positive"), lit("empty")]),
                ]),
                seq(vec![
                    r("value"),
                    lit("is"),
                    opt(lit("not")),
                    phrase("one of"),
                    r("value"),
                    star(seq(vec![lit(","), r("literal")])),
                ]),
            ]),
        ),
        (
            "relation",
            alt(vec![
                phrase("equal to"),
                phrase("not equal to"),
                phrase("greater than"),
                phrase("less than"),
                seq(vec![lit("at"), alt(vec![lit("least"), lit("most")])]),
            ]),
        ),
        (
            // Step 29c: read as the canonical comparison (`tuml::fix::TOLERATED`).
            "accepted",
            alt(crate::tuml::fix::TOLERATED
                .iter()
                .filter(|(_, _, accepted)| *accepted)
                .map(|(written, _, _)| phrase(written))
                .collect()),
        ),
        (
            "value",
            seq(vec![
                r("term"),
                star(seq(vec![
                    alt(vec![lit("plus"), lit("minus"), phrase("followed by")]),
                    r("term"),
                ])),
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
    ]
}
