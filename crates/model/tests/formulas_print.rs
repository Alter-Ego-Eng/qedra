//! Formulas print in their notation, words stay words (moved from the
//! hand-written printer, now printed from the models: step 56a).

use tuml::tuml::{parse, print};

fn model(value: &str) -> String {
    format!(
        "Model M, version 1.\n\nA Motor has:\n  - x: integer from 0 to 100, initially 0\n  - y: integer from 0 to 100, initially 0\n\nThe c of a Motor is {value}.\n"
    )
}

/// The value as `qed fmt` prints it, after checking that reading the
/// print gives what was read.
fn canonical(value: &str) -> String {
    let read = parse(&model(value)).unwrap_or_else(|e| panic!("{value}: {e}"));
    let printed = print(&read).unwrap();
    let again = parse(&printed).unwrap_or_else(|e| panic!("{printed}: {e}"));
    assert_eq!(read, again, "{value} printed as {printed}");
    let line = printed.lines().find(|l| l.starts_with("The c of")).unwrap();
    line["The c of a Motor is ".len()..line.len() - 1].to_string()
}

#[test]
fn formulas_print_in_their_notation() {
    for (written, printed) in [
        ("the x · the y + 1", "the x · the y + 1"),
        ("the x × the y - 1", "the x · the y − 1"),
        ("(the x + the y)²", "(the x + the y)²"),
        ("(the x plus the y)^2", "(the x + the y)²"),
        ("−the x²", "−the x²"),
        ("the x^(1 / 2)", "the x^(1 / 2)"),
        ("the x⁻¹", "the x⁻¹"),
        ("2^the x^the y", "2^the x^the y"),
        ("(2^the x)^the y", "(2^the x)^the y"),
        ("the x − (the y − 1)", "the x − (the y − 1)"),
        ("|the x - the y|", "|the x − the y|"),
        ("⌊the x / 2⌋", "⌊the x / 2⌋"),
        ("⌈the x / 2⌉ + 1", "⌈the x / 2⌉ + 1"),
        ("sqrt(the x)", "√(the x)"),
        ("abs(the x − the y)", "|the x − the y|"),
        ("min(the x, the y, 3)", "min(the x, the y, 3)"),
        ("max(the x, 1) · 2", "max(the x, 1) · 2"),
        ("ln(the x) / exp(the y)", "ln(the x) / exp(the y)"),
        ("the x · −2", "the x · −2"),
    ] {
        assert_eq!(canonical(written), printed, "{written}");
    }
}

#[test]
fn words_stay_words() {
    assert_eq!(canonical("the x"), "the x");
    assert_eq!(
        canonical("the x plus the y times 2"),
        "the x plus the y times 2"
    );
    assert_eq!(
        canonical("the x plus (the y · 2)"),
        "the x plus (the y · 2)"
    );
}

#[test]
fn words_and_formulas_do_not_mix() {
    for wrong in [
        "the x + 1 plus 2",
        "the x · 2 times 3",
        "min(the x)",
        "sqrt(the x, the y)",
        "|the x",
    ] {
        assert!(parse(&model(wrong)).is_err(), "{wrong}");
    }
}
