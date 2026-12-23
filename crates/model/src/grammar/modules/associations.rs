//! Associations, their readings and verbs, relative clauses.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "associations",
        uses: &["description", "name", "lowernames", "multiplicity"],
        rules: vec![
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
        ],
    }
}
