//! Classes and enumerations, with their attributes.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "classes",
        uses: &[
            "article",
            "description",
            "name",
            "small_article",
            "type",
            "range",
            "literal",
        ],
        rules: vec![
            (
                "enumeration",
                seq(vec![
                    r("article"),
                    r("UPPER"),
                    phrase("is one of :"),
                    r("literals"),
                ]),
            ),
            (
                "literals",
                alt(vec![
                    seq(vec![
                        r("enumvalue"),
                        star(seq(vec![lit(","), r("enumvalue")])),
                        lit("."),
                        d(),
                    ]),
                    seq(vec![d(), plus(seq(vec![lit("-"), r("enumvalue"), d()]))]),
                ]),
            ),
            (
                // `Eco (also called Economy)` (step 37a).
                "enumvalue",
                seq(vec![
                    r("UPPER"),
                    opt(seq(vec![lit("("), r("othernames"), lit(")")])),
                ]),
            ),
            (
                "othernames",
                seq(vec![
                    phrase("also called"),
                    r("UPPER"),
                    star(seq(vec![lit("or"), r("UPPER")])),
                ]),
            ),
            (
                // `, also called mail address` after an attribute's or an end's
                // name (step 37a).
                "lowernames",
                seq(vec![
                    lit(","),
                    phrase("also called"),
                    r("name"),
                    star(seq(vec![lit("or"), r("name")])),
                ]),
            ),
            (
                "class",
                seq(vec![
                    r("article"),
                    r("UPPER"),
                    // `A Customer, also called Client or Patron, has:` (step 37a).
                    opt(seq(vec![
                        lit(","),
                        phrase("also called"),
                        r("UPPER"),
                        star(seq(vec![lit("or"), r("UPPER")])),
                        lit(","),
                    ])),
                    r("class_body"),
                ]),
            ),
            (
                "class_body",
                alt(vec![
                    seq(vec![lit("has"), lit(":"), d(), r("attributes")]),
                    seq(vec![
                        lit("has"),
                        lit("no"),
                        lit("attributes"),
                        lit("."),
                        d(),
                    ]),
                    seq(vec![
                        lit("is"),
                        r("kind"),
                        alt(vec![
                            seq(vec![lit("and"), lit("has"), lit(":"), d(), r("attributes")]),
                            seq(vec![lit("."), d()]),
                        ]),
                    ]),
                ]),
            ),
            (
                "kind",
                alt(vec![
                    lit("abstract"),
                    seq(vec![
                        r("small_article"),
                        opt(lit("abstract")),
                        phrase("kind of"),
                        r("UPPER"),
                    ]),
                ]),
            ),
            ("attributes", plus(r("attribute"))),
            (
                "attribute",
                seq(vec![
                    lit("-"),
                    r("name"),
                    // `- email, also called mail address: text` (step 37a).
                    opt(r("lowernames")),
                    lit(":"),
                    r("type"),
                    opt(r("range")),
                    opt(seq(vec![lit(","), lit("initially"), r("literal")])),
                    d(),
                ]),
            ),
        ],
    }
}
