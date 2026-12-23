//! Model transformations (`tuml::transformation`): a grammar of its own.

use super::*;

pub(super) fn module() -> Module {
    let mut rules = transformation_rules();
    rules.push(("description", plus(r("DESCLINE"))));
    Module {
        name: "transformation",
        uses: &[],
        rules,
    }
}

/// Model transformations (`tuml::transformation`).
fn transformation_rules() -> Vec<(&'static str, G)> {
    // One rule for `a` and `an`, so that two places that begin with it
    // are told apart by what follows, not by which copy of it was read.
    let article = || r("article");
    vec![
        (
            "transformation",
            seq(vec![
                lit("Transformation"),
                r("UPPER"),
                lit(","),
                lit("version"),
                r("NUMBER"),
                lit(","),
                lit("from"),
                r("UPPER"),
                star(seq(vec![lit("and"), r("UPPER")])),
                lit("to"),
                r("UPPER"),
                lit("."),
                d(),
                star(alt(vec![r("derived"), r("refusal"), r("mapping")])),
            ]),
        ),
        (
            "refusal",
            seq(vec![
                lit("Refuse"),
                article(),
                r("UPPER"),
                opt(seq(vec![lit("of"), r("UPPER")])),
                opt(seq(vec![lit("at"), r("primary")])),
                lit("if"),
                r("tcondition"),
                lit(":"),
                r("term"),
                lit("."),
                d(),
            ]),
        ),
        (
            "derived",
            seq(vec![
                lit("The"),
                r("name"),
                lit("of"),
                article(),
                r("UPPER"),
                // The class's metamodel, when an earlier source has one of
                // that name.
                opt(seq(vec![lit("of"), r("UPPER")])),
                alt(vec![lit("is"), lit("are")]),
                r("term"),
                lit("."),
                d(),
            ]),
        ),
        (
            "mapping",
            seq(vec![
                lit("Make"),
                article(),
                r("UPPER"),
                opt(r("label")),
                lit("from"),
                r("source"),
                star(seq(vec![lit("and"), r("source")])),
                // `when CONDITION`: the mapping applies only if it holds.
                opt(seq(vec![lit("when"), r("tcondition")])),
                // `.` for a class with no attributes.
                alt(vec![
                    seq(vec![lit(":"), d(), plus(r("item"))]),
                    seq(vec![lit("."), d()]),
                ]),
            ]),
        ),
        (
            "source",
            seq(vec![
                article(),
                r("UPPER"),
                opt(seq(vec![lit("of"), r("UPPER")])),
                opt(seq(vec![lit("("), lit("the"), r("name"), lit(")")])),
            ]),
        ),
        (
            "label",
            seq(vec![lit(","), lit("the"), r("name"), lit(",")]),
        ),
        (
            "item",
            seq(vec![lit("-"), r("name"), lit(":"), r("term"), d()]),
        ),
        (
            "term",
            seq(vec![
                r("part"),
                star(seq(vec![phrase("followed by"), r("part")])),
            ]),
        ),
        (
            "part",
            seq(vec![
                r("primary"),
                star(seq(vec![lit("minus"), r("primary")])),
                opt(seq(vec![phrase("indented by"), r("NUMBER")])),
            ]),
        ),
        (
            "tcases",
            alt(vec![
                seq(vec![
                    lit("("),
                    plus(seq(vec![r("term"), lit("if"), r("tcondition"), lit(",")])),
                    lit("otherwise"),
                    r("term"),
                    lit(")"),
                ]),
                seq(vec![lit("("), r("term"), lit(")")]),
            ]),
        ),
        (
            "primary",
            alt(vec![
                r("tcases"),
                r("NUMBER"),
                // `negative 18`, or `negative the value of …`: negated.
                seq(vec![lit("negative"), r("primary")]),
                r("STRING"),
                lit("true"),
                lit("false"),
                lit("nothing"),
                // Line breaks, which a quoted text cannot hold.
                phrase("a new line"),
                phrase("a blank line"),
                // `the texts "a", "b" and "c"`: a list of texts.
                seq(vec![
                    phrase("the texts"),
                    r("STRING"),
                    star(seq(vec![lit(","), r("STRING")])),
                    opt(seq(vec![lit("and"), r("STRING")])),
                ]),
                seq(vec![lit("whether"), r("tcondition")]),
                seq(vec![
                    article(),
                    r("UPPER"),
                    opt(r("label")),
                    lit("from"),
                    r("primary"),
                    star(seq(vec![lit(","), lit("and"), r("primary")])),
                ]),
                // `an Atom with text "self"`: an instance, its fields in
                // order, `and` before the last.
                seq(vec![
                    article(),
                    r("UPPER"),
                    lit("with"),
                    r("name"),
                    r("primary"),
                    star(seq(vec![lit(","), r("name"), r("primary")])),
                    opt(seq(vec![lit("and"), r("name"), r("primary")])),
                ]),
                seq(vec![
                    phrase("for each"),
                    r("name"),
                    lit("of"),
                    r("primary"),
                    // A second list walked side by side.
                    opt(seq(vec![
                        phrase("and each"),
                        r("name"),
                        lit("of"),
                        r("primary"),
                    ])),
                    opt(seq(vec![phrase("such that"), r("tcondition")])),
                    lit(","),
                    r("primary"),
                ]),
                seq(vec![
                    lit("each"),
                    alt(vec![
                        seq(vec![r("UPPER"), phrase("identified by"), r("primary")]),
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("primary"),
                            opt(seq(vec![phrase("such that"), r("tcondition")])),
                            opt(seq(vec![phrase("sorted by"), r("primary")])),
                        ]),
                    ]),
                ]),
                seq(vec![
                    lit("the"),
                    alt(vec![
                        seq(vec![
                            alt(vec![
                                lit("first"),
                                lit("last"),
                                lit("number"),
                                lit("concatenation"),
                            ]),
                            lit("of"),
                            r("primary"),
                        ]),
                        seq(vec![
                            alt(vec![
                                phrase("snake case"),
                                phrase("kebab case"),
                                phrase("camel case"),
                                phrase("constant case"),
                                lit("words"),
                                lit("plural"),
                            ]),
                            lit("of"),
                            r("primary"),
                        ]),
                        seq(vec![r("UPPER"), phrase("identified by"), r("primary")]),
                        // `the distinct currency of …`, and `the distinct of
                        // the query`: an attribute named `distinct`.
                        seq(vec![
                            lit("distinct"),
                            alt(vec![seq(vec![r("name"), lit("of")]), lit("of")]),
                            r("primary"),
                        ]),
                        // `the part of the values before the value`: the
                        // elements before one of them.
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("primary"),
                            opt(seq(vec![lit("before"), r("primary")])),
                        ]),
                        r("name"),
                    ]),
                ]),
            ]),
        ),
        (
            "tcondition",
            seq(vec![
                r("tclause"),
                alt(vec![
                    star(seq(vec![lit("and"), r("tclause")])),
                    plus(seq(vec![lit("or"), r("tclause")])),
                ]),
            ]),
        ),
        (
            "tclause",
            alt(vec![
                seq(vec![lit("not"), lit("("), r("tcondition"), lit(")")]),
                seq(vec![lit("("), r("tcondition"), lit(")")]),
                seq(vec![
                    lit("there"),
                    lit("is"),
                    article(),
                    alt(vec![
                        seq(vec![
                            r("UPPER"),
                            lit("within"),
                            r("term"),
                            opt(seq(vec![phrase("such that"), r("tcondition")])),
                        ]),
                        seq(vec![
                            r("name"),
                            lit("of"),
                            r("term"),
                            phrase("such that"),
                            r("tcondition"),
                        ]),
                    ]),
                ]),
                seq(vec![
                    r("term"),
                    lit("has"),
                    alt(vec![article(), lit("no")]),
                    r("name"),
                ]),
                seq(vec![r("term"), lit("is"), article(), r("UPPER")]),
                seq(vec![r("term"), lit("is"), r("relation"), r("term")]),
            ]),
        ),
        (
            "relation",
            alt(vec![
                phrase("equal to"),
                phrase("not equal to"),
                phrase("greater than"),
                phrase("less than"),
                phrase("at least"),
                phrase("at most"),
            ]),
        ),
        ("article", alt(vec![lit("a"), lit("an")])),
        ("name", plus(r("LOWER"))),
    ]
}
