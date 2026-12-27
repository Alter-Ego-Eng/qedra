//! What an editor needs from the parser: every syntax error at once (the
//! parser resumes at the next declaration), and what the grammar allows at
//! a cursor (completion).

use tuml::Expected;

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 9, initially 0

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

fn words(e: &[Expected]) -> Vec<String> {
    e.iter()
        .filter_map(|e| match e {
            Expected::Word(w) => Some(w.clone()),
            Expected::Symbol(s) => Some((*s).to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_valid_model_has_no_problems() {
    assert!(tuml::problems(LAMP).is_empty());
}

#[test]
fn every_broken_declaration_is_reported() {
    let text = "Model Lamp, version 1.

A Lamp has:
  - level integer from 0 to 9, initially 0

A Switch has:
  - on: boolean, initially false

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off turns Lit
";
    let p = tuml::problems(text);
    let at: Vec<(u32, u32)> = p.iter().map(|e| (e.pos.line, e.pos.column)).collect();
    // After the name "level integer from", a colon; the reserved word `on`;
    // and `turns`.
    assert_eq!(at, [(4, 24), (7, 5), (11, 19)], "{p:#?}");
    assert!(p[2].message.contains("\"becomes\""), "{}", p[2].message);
    assert!(p[2].expected.contains(&Expected::Word("becomes".into())));
}

#[test]
fn an_unknown_name_is_reported_when_the_syntax_is_right() {
    let text = LAMP.replace("on press, Off becomes Lit", "on press, Off becomes Bright");
    let p = tuml::problems(&text);
    assert_eq!(p.len(), 1);
    assert!(p[0].message.contains("Bright"), "{}", p[0].message);
}

#[test]
fn completion_after_a_source_state_offers_what_it_does() {
    // The cursor at the end of "  - on press, Off " on line 8.
    let e = tuml::expected_at(LAMP, 8, 19, false);
    assert_eq!(words(&e), ["stays", "becomes"]);
}

#[test]
fn completion_ignores_the_word_being_typed() {
    // The cursor after "  - on press, Off bec".
    let text = LAMP.replace("Off becomes Lit", "Off bec");
    let e = tuml::expected_at(&text, 8, 22, false);
    assert_eq!(words(&e), ["stays", "becomes"]);
}

#[test]
fn completion_of_a_type_offers_the_type_words_and_names() {
    let text = "Model Lamp, version 1.\n\nA Lamp has:\n  - level: ";
    let e = tuml::expected_at(text, 4, 12, false);
    let w = words(&e);
    for t in ["integer", "boolean", "text", "decimal", "optional"] {
        assert!(w.contains(&t.to_string()), "{t} in {w:?}");
    }
    assert!(
        e.iter().any(|x| matches!(x, Expected::Upper(_))),
        "an enumeration or class name: {e:?}"
    );
}

#[test]
fn completion_after_a_comma_offers_what_may_follow_it() {
    // "  - level: integer from 0 to 9," : "initially" (and nothing else here).
    let text = "Model Lamp, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 9, ";
    let e = tuml::expected_at(text, 4, 33, false);
    assert!(words(&e).contains(&"initially".to_string()), "{e:?}");
}

#[test]
fn completion_in_a_patch_offers_the_operations() {
    let text = "Patch for Lamp, version 1.\n\n";
    let e = tuml::expected_at(text, 3, 1, true);
    let w = words(&e);
    for op in ["Add", "Replace", "Remove"] {
        assert!(w.contains(&op.to_string()), "{op} in {w:?}");
    }
}
