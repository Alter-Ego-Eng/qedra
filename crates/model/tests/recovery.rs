//! After an error, reading resumes at the next item of the list it is in,
//! or at the next declaration (step 56b), so that every error of a model
//! is told at once; and an error says what the grammar expects there.

use tuml::tuml::{Expected, patch_problems};
use tuml::tuml::{expected_at, problems};

fn told(text: &str) -> Vec<String> {
    problems(text)
        .iter()
        .map(|e| format!("{}:{} {}", e.pos.line, e.pos.column, e.message))
        .collect()
}

#[test]
fn each_item_of_a_list_recovers() {
    let text = "Model M, version 1.\n\
        A Mode is one of:\n  - eco\n    > Slow.\n  - Fast\n  - normal\n\
        A Pump has:\n  - Rate: integer\n  - mode: Mode\n  - flow integer\n\
        State machine Run for a Pump:\n  - states: Off (initial), On\n  - on start, Off becames On\n  - on stop, on becomes Off\n\
        The Pump First has:\n  - Rate: 3\n  - mode: Fast\n  - flow 4\n";
    let lines: Vec<u32> = problems(text).iter().map(|e| e.pos.line).collect();
    assert_eq!(lines, [3, 6, 8, 11, 13, 14, 16, 18], "{:#?}", told(text));
}

#[test]
fn a_word_left_out_before_an_article_is_read_on() {
    let text = "Model M, version 1.\n\
        A Pump has:\n  - rate: integer from 0 to 9\n\
        Rule \"slow\" a Pump:\n  the rate is at most.\n\
        The double a Pump is the rate.\n";
    assert_eq!(
        told(text),
        [
            "4:13 expected \"for\", found \"a\"",
            "5:22 expected a value (a number, text in quotes, true, false, an enumeration value or \"the …\"), found \".\"",
            "6:12 expected \"of\", found \"a\"",
        ]
    );
}

#[test]
fn an_error_names_every_choice() {
    let one = |text: &str| told(&format!("Model M, version 1.\n{text}")).join("; ");
    assert_eq!(
        one("The Pump First\n"),
        "3:1 expected \"has:\" or \".\", found the end of the file"
    );
    assert_eq!(
        one("A Pump, also called Engine, is one of: A, B.\n"),
        "2:32 expected \"abstract\", \"a kind of\", \"an actor\", \"text written as\" or, without \"also called\" (an enumeration has no other names), \"one of\" or \"defined in code\", found \"one\""
    );
    assert_eq!(
        one("Operation double with x (integer) gives integer, decreasing the x.\n"),
        "2:66 expected \":\" (only an operation with a body calls itself, so only one has a measure), found \".\""
    );
}

/// What an error keeps from being read is its consequence, not told again:
/// the other end of an association, a value or an attribute misspelt.
#[test]
fn what_an_error_hides_is_not_told() {
    let text = "Model M, version 1.\n\
        A Room has:\n  - Area: integer from 0 to 9\n\
        Rule \"big\" for a Room:\n  the area is at least 1.\n\
        A Door has no attributes.\n\
        Association Leads:\n  - towards: Room\n  - doors: list of oDor\n\
        Rule \"closed\" for a Door:\n  the towards is present.\n";
    let all = tuml::tuml::parse_all(text).unwrap_err();
    let lines: Vec<u32> = all.iter().map(|e| e.pos.line).collect();
    assert_eq!(lines, [3, 9], "{all:#?}");
}

/// The declarations of a patch are read by the same grammar, but for the
/// states of a state machine, which a patch may leave out.
#[test]
fn a_patch_leaves_out_the_states_it_does_not_change() {
    let machine = "State machine Run for a Pump:\n    - on stop, On becomes Off\n";
    let patch = format!("Patch for M, version 1.\n\nAdd:\n  {machine}");
    assert_eq!(patch_problems(&patch), []);
    let model = format!("Model M, version 1.\n{machine}");
    assert_eq!(told(&model), ["3:7 expected \"states\", found \"on\""]);
}

#[test]
fn completion_offers_what_the_grammar_reads() {
    let text = "Model M, version 1.\nOperation double ";
    let offered = expected_at(text, 2, 18, false);
    for w in ["for", "with", "gives", "is"] {
        assert!(offered.contains(&Expected::Word(w.into())), "{offered:?}");
    }
}
