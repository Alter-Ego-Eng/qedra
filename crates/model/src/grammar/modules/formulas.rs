//! Formulas (step 57): a value in mathematical notation, joined to the
//! words at `value` and reading their `factor`s as atoms. A lone factor is
//! words: a formula has an operator, a minus sign or a function, which the
//! `strict` rules require, so one symbol after a factor decides which is
//! read. The lexer reads a function's name with its `(` (`min(`) and a run
//! of superscript digits (`²`, `⁻¹`) as one token each; ASCII spellings
//! (`-`, `*`-free `x`, `×`, `⋅`) are rewritten by `qed fmt`.

use super::*;

const FUNCTIONS: [&str; 11] = [
    "sqrt(", "abs(", "min(", "max(", "exp(", "ln(", "sin(", "cos(", "tan(", "floor(", "ceil(",
];
const DIGITS: [&str; 10] = ["⁰", "¹", "²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹"];

pub(super) fn module() -> Module {
    let add = || alt(vec![lit("+"), lit("−")]);
    let mul = || alt(vec![lit("·"), lit("/")]);
    Module {
        name: "formulas",
        uses: &["factor", "value"],
        rules: vec![
            // At least one operator, minus sign or function.
            (
                "formula",
                alt(vec![
                    seq(vec![
                        r("strict_term"),
                        star(seq(vec![add(), r("formula_term")])),
                    ]),
                    seq(vec![r("factor"), plus(seq(vec![add(), r("formula_term")]))]),
                ]),
            ),
            (
                "strict_term",
                alt(vec![
                    seq(vec![
                        r("strict_signed"),
                        star(seq(vec![mul(), r("signed")])),
                    ]),
                    seq(vec![r("factor"), plus(seq(vec![mul(), r("signed")]))]),
                ]),
            ),
            (
                "strict_signed",
                alt(vec![
                    seq(vec![lit("−"), r("signed")]),
                    seq(vec![r("function"), opt(r("exponent"))]),
                    seq(vec![r("factor"), r("exponent")]),
                ]),
            ),
            (
                "formula_term",
                seq(vec![r("signed"), star(seq(vec![mul(), r("signed")]))]),
            ),
            // A minus sign binds less tightly than a power: `−x²` is `−(x²)`.
            (
                "signed",
                alt(vec![
                    seq(vec![lit("−"), r("signed")]),
                    seq(vec![r("atom"), opt(r("exponent"))]),
                ]),
            ),
            ("atom", alt(vec![r("factor"), r("function")])),
            // Powers group to the right: `a^b^c` is `a^(b^c)`.
            (
                "exponent",
                alt(vec![seq(vec![lit("^"), r("signed")]), r("superscript")]),
            ),
            (
                "superscript",
                seq(vec![
                    opt(lit("⁻")),
                    plus(alt(DIGITS.iter().map(|d| lit(d)).collect())),
                ]),
            ),
            (
                "function",
                alt(vec![
                    seq(vec![lit("√"), lit("("), r("value"), lit(")")]),
                    seq(vec![lit("|"), r("value"), lit("|")]),
                    seq(vec![lit("⌊"), r("value"), lit("⌋")]),
                    seq(vec![lit("⌈"), r("value"), lit("⌉")]),
                    // `min(` and `max(` take two values or more, the others one.
                    seq(vec![
                        alt(FUNCTIONS.iter().map(|f| lit(f)).collect()),
                        r("value"),
                        star(seq(vec![lit(","), r("value")])),
                        lit(")"),
                    ]),
                ]),
            ),
        ],
    }
}
