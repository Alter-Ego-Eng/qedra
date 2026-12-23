//! Derived values, instances and their values, preferences.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "instances",
        uses: &[
            "name",
            "small_article",
            "value",
            "description",
            "condition",
            "fix_effect",
        ],
        rules: vec![
            (
                "derived",
                seq(vec![
                    lit("The"),
                    r("name"),
                    lit("of"),
                    r("small_article"),
                    r("UPPER"),
                    lit("is"),
                    r("value"),
                    lit("."),
                    d(),
                ]),
            ),
            // An instance (step 38a): `The House Courtyard has:` and its values.
            (
                "instance",
                seq(vec![
                    lit("The"),
                    r("UPPER"),
                    r("UPPER"),
                    alt(vec![
                        seq(vec![lit("."), d()]),
                        seq(vec![lit("has"), lit(":"), d(), plus(r("slot"))]),
                    ]),
                ]),
            ),
            (
                "slot",
                seq(vec![
                    lit("-"),
                    r("name"),
                    lit(":"),
                    r("datum"),
                    star(seq(vec![alt(vec![lit(","), lit("and")]), r("datum")])),
                ]),
            ),
            (
                "datum",
                alt(vec![
                    seq(vec![opt(lit("negative")), r("NUMBER")]),
                    r("STRING"),
                    lit("true"),
                    lit("false"),
                    r("UPPER"),
                ]),
            ),
            // A preference (step 49): weighted, sourced, evaluated on instances.
            (
                "preference",
                seq(vec![
                    lit("Preference"),
                    r("STRING"),
                    lit("for"),
                    r("small_article"),
                    r("UPPER"),
                    lit(":"),
                    r("condition"),
                    lit("."),
                    r("preference_items"),
                    d(),
                ]),
            ),
            (
                "preference_items",
                seq(vec![
                    seq(vec![lit("-"), lit("weight"), r("NUMBER")]),
                    opt(seq(vec![
                        lit("-"),
                        lit("applies"),
                        lit("if"),
                        r("condition"),
                    ])),
                    opt(seq(vec![
                        lit("-"),
                        lit("conflicts"),
                        lit("with"),
                        r("STRING"),
                        star(seq(vec![alt(vec![lit(","), lit("and")]), r("STRING")])),
                    ])),
                    seq(vec![lit("-"), lit("source"), r("STRING")]),
                    opt(seq(vec![
                        lit("-"),
                        lit("fix"),
                        lit(":"),
                        r("fix_effect"),
                        star(seq(vec![lit("and"), r("fix_effect")])),
                    ])),
                ]),
            ),
        ],
    }
}
