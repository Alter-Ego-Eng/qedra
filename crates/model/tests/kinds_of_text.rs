//! Kinds of text (step 59): `email address` is a text with the length, the
//! format and the mark of its kind, shipped with qed or declared by the
//! model, unless the attribute or the parameter says otherwise. What a value
//! says for itself is what is printed. The gate's check (R.Kind) is in the
//! gate fixture `model/fixtures/gate/broken-text-kinds`.

use tuml::ir::{Attribute, Model, Sensitivity};

const CONTACTS: &str = r#"Model Contacts, version 1.

A TaxCode, also called FiscalCode, is text of exactly 16 characters, personal data.
> The code the tax office knows a person by.

A RunId is text written as an uppercase letter then "-" then 2 digits.

A Customer has:
  - name: person name
  - email: email address
  - office email: optional email address of at most 100 characters, not personal data
  - tax code: tax code
  - run: run id of at most 4 characters
  - pin: password
  - phones: list of at most 3 phone number

State machine Life for a Customer:
  - states: Active (initial), Gone (final)
  - on rename with new name (person name), Active becomes Active, then set the name to the new name
  - on leave with why (text of at most 80 characters, personal data), Active becomes Gone

Query customers by email with wanted (email address):
  each Customer such that the email is equal to the wanted.
"#;

fn contacts() -> Model {
    tuml::parse(CONTACTS).unwrap()
}

fn attr<'m>(m: &'m Model, name: &str) -> &'m Attribute {
    let all = m.classes.iter().flat_map(|c| &c.attrs);
    all.into_iter().find(|a| a.name == name).unwrap()
}

fn refused(attribute: &str, before: &str) -> String {
    let text = format!("Model M, version 1.\n\n{before}A Box has:\n  - x: {attribute}\n");
    match tuml::parse(&text) {
        Ok(_) => panic!("accepted:\n{text}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_model_of_kinds_is_printed_as_written() {
    assert_eq!(tuml::print(&contacts()).unwrap(), CONTACTS);
    assert_eq!(tuml::format(CONTACTS).unwrap(), CONTACTS);
}

#[test]
fn a_value_has_what_its_kind_says() {
    let m = contacts();
    let email = attr(&m, "email");
    assert_eq!(email.length, Some(254));
    assert_eq!(email.format.as_deref(), Some("EmailAddress"));
    assert_eq!(email.sensitivity, Some(Sensitivity::Personal));
    let code = attr(&m, "taxCode");
    assert_eq!((code.minimum_length, code.length), (Some(16), Some(16)));
    assert_eq!(code.format, None);
    let pin = attr(&m, "pin");
    assert_eq!((pin.minimum_length, pin.length), (Some(8), Some(128)));
    assert_eq!(pin.sensitivity, Some(Sensitivity::Secret));
    let wanted = &m.queries[0].params[0];
    assert_eq!(wanted.sensitivity, Some(Sensitivity::Personal));
    assert_eq!(wanted.format.as_deref(), Some("EmailAddress"));
}

#[test]
fn a_value_says_otherwise_with_the_words_of_a_text() {
    let m = contacts();
    let office = attr(&m, "officeEmail");
    assert_eq!(office.length, Some(100));
    assert_eq!(office.sensitivity, None);
    // What it does not say is still the kind's.
    assert_eq!(office.format.as_deref(), Some("EmailAddress"));
    let named = office.named_kind.as_ref().unwrap();
    assert!(named.own_length && named.own_mark && !named.own_format && !named.own_minimum);
}

#[test]
fn the_kinds_a_model_names_are_in_its_ir() {
    let kinds: Vec<(String, bool)> = contacts()
        .formats
        .into_iter()
        .map(|f| (f.name, f.shipped))
        .collect();
    let kinds: Vec<(&str, bool)> = kinds.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    assert_eq!(
        kinds,
        [
            ("TaxCode", false),
            ("RunId", false),
            ("EmailAddress", true),
            ("PersonName", true),
            ("PhoneNumber", true),
            ("Password", true),
        ]
    );
}

#[test]
fn what_a_kind_says_already_is_not_repeated() {
    let text = |t: &str| format!("Model M, version 1.\n\nA Box has:\n  - x: {t}\n");
    for (written, canonical) in [
        ("email address of at most 254 characters", "email address"),
        ("email address, personal data", "email address"),
        ("email", "email address"),
        ("surname", "person name"),
        ("country code of exactly 2 characters", "country code"),
    ] {
        let m = tuml::parse(&text(written)).unwrap();
        assert_eq!(tuml::print(&m).unwrap(), text(canonical), "{written}");
    }
}

#[test]
fn a_model_declares_a_kind_of_the_same_name_for_itself() {
    let m = tuml::parse(
        "Model M, version 1.\n\nA PersonName is text of at most 40 characters.\n\nA Box has:\n  - x: person name\n",
    )
    .unwrap();
    let x = attr(&m, "x");
    assert_eq!((x.length, &x.sensitivity), (Some(40), &None));
    assert_eq!(m.formats.len(), 1);
}

#[test]
fn a_kind_that_does_not_fit_is_refused() {
    let e = refused("emial address", "");
    assert!(e.contains("unknown type \"emial address\""), "{e}");
    let e = refused(
        "email address",
        "An EmailAddress is one of: Work, Home.\n\n",
    );
    assert!(e.contains("something else in this model"), "{e}");
    let e = refused("title, not personal data", "");
    assert!(e.contains("not personal data already"), "{e}");
    let e = refused("text of at most 9 characters, not personal data", "");
    assert!(e.contains("leave it out"), "{e}");
    // Nothing a kind says is dropped in silence.
    let e = refused(
        "text written as a Code",
        "A Code is text of exactly 2 characters written as 2 digits, personal data.\n\n",
    );
    assert!(e.contains("write \"code\" as the type"), "{e}");
    let e = refused("integer", "A Code is text.\n\n");
    assert!(e.contains("a length"), "{e}");
}

#[test]
fn every_shipped_kind_is_read_by_each_of_its_names() {
    let shipped = tuml::kinds::shipped();
    assert!(shipped.len() > 8);
    let mut seen = std::collections::BTreeSet::new();
    for k in shipped {
        assert!(k.description.is_some(), "{}", k.name);
        for name in std::iter::once(&k.name).chain(&k.synonyms) {
            let words = tuml::kinds::words(name);
            assert!(seen.insert(words.clone()), "{words} names two kinds");
            let text = format!("Model M, version 1.\n\nA Box has:\n  - x: {words}\n");
            let m = tuml::parse(&text).unwrap_or_else(|e| panic!("{words}: {e}"));
            assert_eq!(attr(&m, "x").named_kind.as_ref().unwrap().kind, k.id);
        }
    }
}

const NOTES: &str = r#"Model Notes, version 1.

A text has at most 200 characters unless it says otherwise.

A RunId is text written as an uppercase letter then "-" then 2 digits.

A Word is text written as one or more letters.

A TaxCode is text of at most 16 characters.

A Note has:
  - line: text
  - body: text of at most 9000 characters
  - lines: list of at most 5 text
  - email: email address
  - run: text written as a RunId
  - word: word
  - title: title
  - code: tax code of at most 200 characters
  - size: integer from 0 to 9

Query notes like with wanted (text):
  each Note such that the line is equal to the wanted.
"#;

#[test]
fn a_model_states_the_most_characters_of_its_texts() {
    let text = NOTES;
    let m = tuml::parse(text).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), text);
    assert_eq!(tuml::format(text).unwrap(), text);
    let length = |n: &str| (attr(&m, n).length, attr(&m, n).default_length);
    assert_eq!(length("line"), (Some(200), true));
    assert_eq!(length("lines"), (Some(200), true));
    // What says its own, or has one by its kind, keeps it.
    assert_eq!(length("body"), (Some(9000), false));
    assert_eq!(length("email"), (Some(254), false));
    // A format that bounds a text says otherwise; one that does not, not.
    assert_eq!(length("run"), (None, false));
    assert_eq!(length("word"), (Some(200), true));
    assert_eq!(length("size"), (None, false));
    assert_eq!(m.queries[0].params[0].length, Some(200));
    // More than its kind says is its own, though the model says it too.
    assert_eq!(length("code"), (Some(200), false));
    // The same number, stated: printed once.
    let again = text.replace("- line: text", "- line: text of at most 200 characters");
    assert_eq!(tuml::print(&tuml::parse(&again).unwrap()).unwrap(), text);
}

#[test]
fn a_patch_changes_the_most_characters_of_the_texts_that_say_nothing() {
    let text = NOTES;
    let change = "Patch for Notes, version 1.\n\nReplace:\n  A text has at most 80 characters unless it says otherwise.\n";
    let m = tuml::apply(text, change).unwrap();
    assert_eq!(attr(&m, "line").length, Some(80));
    assert_eq!(attr(&m, "body").length, Some(9000));
    let twice = change.replace("Replace:", "Add:");
    let e = tuml::apply(text, &twice).unwrap_err().to_string();
    assert!(e.contains("use \"Replace:\""), "{e}");
}
