//! Target models (`tuml::target`): a grammar of its own.

use super::*;

pub(super) fn module() -> Module {
    let mut rules = target_rules();
    rules.push(("description", plus(r("DESCLINE"))));
    rules.push(("bound", seq(vec![opt(lit("negative")), r("NUMBER")])));
    Module {
        name: "target",
        uses: &[],
        rules,
    }
}

/// Storage, reserved words and statuses.
fn target_rules() -> Vec<(&'static str, G)> {
    vec![
        (
            "target",
            seq(vec![
                lit("Target"),
                r("UPPER"),
                lit(","),
                lit("version"),
                r("NUMBER"),
                lit("."),
                d(),
                opt(r("language")),
                r("storage"),
                opt(r("values")),
                opt(r("reserved")),
                opt(r("statuses")),
                opt(r("refused")),
                opt(r("emulated")),
                opt(r("idioms")),
            ]),
        ),
        (
            "idioms",
            seq(vec![
                lit("Idioms"),
                lit(":"),
                plus(seq(vec![
                    lit("-"),
                    alt(crate::tuml::target::IDIOMS
                        .iter()
                        .map(|(_, w)| phrase(w))
                        .collect()),
                    r("description"),
                ])),
            ]),
        ),
        (
            "storage",
            seq(vec![
                phrase("Integers are stored"),
                alt(vec![
                    phrase("as unbounded integers ."),
                    phrase("in registers exactly as wide as their range ."),
                    seq(vec![
                        phrase("in the first type that holds their range :"),
                        plus(r("storage_type")),
                    ]),
                ]),
            ]),
        ),
        (
            "values",
            seq(vec![
                phrase("Values are written :"),
                plus(seq(vec![
                    lit("-"),
                    alt(crate::tuml::target::VALUES
                        .iter()
                        .map(|(_, w)| phrase(w))
                        .collect()),
                    lit(":"),
                    r("STRING"),
                ])),
            ]),
        ),
        (
            "storage_type",
            seq(vec![
                lit("-"),
                r("STRING"),
                lit(":"),
                alt(vec![lit("signed"), lit("unsigned")]),
                r("NUMBER"),
                lit("bits"),
                lit(","),
                lit("from"),
                r("bound"),
                lit("to"),
                r("bound"),
                opt(seq(vec![
                    phrase(", also written"),
                    r("STRING"),
                    star(seq(vec![lit(","), r("STRING")])),
                ])),
            ]),
        ),
        (
            "language",
            seq(vec![
                lit("Language"),
                lit(":"),
                plus(seq(vec![lit("-"), r("fact"), d()])),
            ]),
        ),
        (
            "fact",
            alt(crate::tuml::target::facts()
                .iter()
                .map(|(_, w)| phrase(w))
                .collect()),
        ),
        (
            "reserved",
            seq(vec![
                phrase("Reserved words , written with the"),
                alt(vec![
                    seq(vec![
                        lit("prefix"),
                        r("STRING"),
                        opt(seq(vec![phrase("and the suffix"), r("STRING")])),
                    ]),
                    seq(vec![lit("suffix"), r("STRING")]),
                ]),
                lit(":"),
                r("STRING"),
                star(seq(vec![lit(","), r("STRING")])),
                lit("."),
            ]),
        ),
        (
            "statuses",
            seq(vec![lit("Statuses"), lit(":"), plus(r("status"))]),
        ),
        (
            "status",
            seq(vec![
                lit("-"),
                r("outcome"),
                lit(":"),
                r("STRING"),
                r("description"),
            ]),
        ),
        (
            "refused",
            seq(vec![
                lit("Refused"),
                lit(":"),
                plus(seq(vec![lit("-"), r("construct"), r("description")])),
            ]),
        ),
        (
            "emulated",
            seq(vec![
                lit("Emulated"),
                lit(":"),
                plus(seq(vec![
                    lit("-"),
                    alt(vec![
                        phrase("lists unrolled"),
                        phrase("quantifiers as loops"),
                    ]),
                    r("description"),
                ])),
            ]),
        ),
        (
            "construct",
            alt(vec![
                phrase("an integer without a range"),
                phrase("a range wider than 32 bits"),
                phrase("a value without an initial value"),
                phrase("a decimal"),
                lit("text"),
                phrase("an identifier"),
                phrase("a reference to an object"),
                phrase("an optional value"),
                phrase("several values"),
                phrase("a list without a maximum"),
                phrase("an association"),
                phrase("a class hierarchy"),
                phrase("a call to an operation"),
                phrase("a recursive operation"),
                phrase("a value computed in rounds"),
            ]),
        ),
        (
            "outcome",
            alt(vec![
                lit("ok"),
                phrase("invalid argument"),
                phrase("out of range"),
                phrase("not allowed"),
                lit("refused"),
                phrase("rule broken"),
            ]),
        ),
    ]
}
