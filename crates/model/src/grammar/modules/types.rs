//! Types: ranges, measures with units, multiplicities, text lengths.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "types",
        uses: &["name"],
        rules: vec![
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
        ],
    }
}
