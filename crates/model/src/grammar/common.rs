//! The rules every grammar shares: declarations, items, conditions and values.

use super::*;

pub(super) fn common_rules() -> Vec<(&'static str, G)> {
    vec![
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
        (
            "range",
            seq(vec![lit("from"), r("bound"), lit("to"), r("bound")]),
        ),
        ("bound", seq(vec![opt(lit("negative")), r("NUMBER")])),
        (
            "literal",
            alt(vec![
                r("bound"),
                r("STRING"),
                lit("true"),
                lit("false"),
                r("UPPER"),
            ]),
        ),
        (
            "type",
            seq(vec![
                opt(r("multiplicity")),
                opt(seq(vec![
                    alt(vec![lit("reference"), lit("references")]),
                    lit("to"),
                ])),
                alt(vec![r("decimal_measure"), r("typename")]),
            ]),
        ),
        // A measure with decimals (attributes and parameters): its resolution.
        (
            "decimal_measure",
            seq(vec![
                r("measure"),
                lit("with"),
                r("NUMBER"),
                lit("decimals"),
            ]),
        ),
        (
            "multiplicity",
            alt(vec![
                lit("optional"),
                seq(vec![
                    phrase("list of"),
                    opt(seq(vec![phrase("at most"), r("NUMBER")])),
                ]),
                phrase("one or more"),
            ]),
        ),
        (
            "typename",
            alt(vec![
                seq(vec![lit("text"), opt(r("text_length"))]),
                lit("integer"),
                lit("decimal"),
                lit("boolean"),
                lit("identifier"),
                r("measure"),
                r("UPPER"),
            ]),
        ),
        // A measure (step 48): whole numbers of a unit, an integer in the IR.
        ("measure", seq(vec![lit("measure"), lit("in"), r("unit")])),
        // The unit of a measure: names from `model/units/units.tuml`.
        (
            "unit",
            seq(vec![
                opt(r("unit_power")),
                r("name"),
                opt(seq(vec![lit("per"), opt(r("unit_power")), r("name")])),
            ]),
        ),
        ("unit_power", alt(vec![lit("square"), lit("cubic")])),
        (
            "text_length",
            seq(vec![
                lit("of"),
                phrase("at most"),
                r("NUMBER"),
                lit("characters"),
            ]),
        ),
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
        (
            "association",
            seq(vec![
                lit("Association"),
                r("UPPER"),
                lit(":"),
                d(),
                r("end"),
                plus(r("end")),
                // `- the house contains the spaces` (step 37d).
                star(r("reading")),
            ]),
        ),
        (
            "reading",
            seq(vec![
                lit("-"),
                lit("the"),
                // The name and the verb: one run of words, at least two,
                // which the model's declared verbs split (as in
                // `relative`); written `name verb`, the grammar had a
                // derivation for each split.
                r("LOWER"),
                plus(r("LOWER")),
                lit("the"),
                r("name"),
            ]),
        ),
        // The words of a declared verb: lowercase words that cannot follow
        // a value (`stands on`, `holds in its garden`), one run of them.
        ("verb", r("name")),
        // `that the house stands on`, `that contains the space`.
        (
            "relative",
            seq(vec![
                lit("that"),
                alt(vec![
                    // `that the house stands on`: one run of words, at least
                    // two, as the parser reads it; the model's declared
                    // verbs tell the name from the verb (the resolver).
                    seq(vec![lit("the"), r("LOWER"), plus(r("LOWER"))]),
                    seq(vec![r("verb"), lit("the"), r("name")]),
                    // `that is contained by the house` (step 37h).
                    seq(vec![
                        alt(vec![lit("is"), lit("are")]),
                        r("verb"),
                        lit("by"),
                        lit("the"),
                        r("name"),
                    ]),
                ]),
            ]),
        ),
        (
            "end",
            seq(vec![
                lit("-"),
                r("name"),
                opt(r("lowernames")),
                lit(":"),
                opt(r("multiplicity")),
                r("UPPER"),
                d(),
            ]),
        ),
    ]
    .into_iter()
    .chain(super::conditions::condition_rules())
    .collect()
}
