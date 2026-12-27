//! Answers to a request for a patch (step 63b): free text, then the
//! delimiter, then one patch or one refusal; the refusal read and printed;
//! and answers made to be misread.

use tuml::patches::Refusal;
use tuml::tuml::reply::{self, extract, print, refusal, refusal_of};
use tuml::tuml::{self as text, expected_at};

const PATCH: &str = "Patch for Shop, version 1.\n\nRemove Customer.\n";
const NO: &str =
    "This cannot be done to Order and Customer, because:\n> The model says nothing of it.\n";

const SHOP: &str = "Model Shop, version 1.\n\nA Customer has:\n  - name: text\n\nAn Order has:\n  - total: integer from 0 to 9, initially 0\n";

fn applied(patch: &str) -> Vec<String> {
    let errors = text::apply_all(SHOP, patch).err().unwrap_or_default();
    errors.iter().map(ToString::to_string).collect()
}

#[test]
fn a_refusal_reads_and_prints_as_written() {
    let r = refusal(NO).unwrap().unwrap();
    assert_eq!(r.elements, ["Order", "Customer"]);
    assert_eq!(r.reason, "The model says nothing of it.");
    assert_eq!(print(&r).unwrap(), NO);
    let r = Refusal {
        elements: vec![],
        reason: "One reason.\n\nAnd \"another\": \\ ``` Patch for X, version 1.".into(),
    };
    let written = print(&r).unwrap();
    assert!(written.starts_with("This cannot be done, because:\n> One reason.\n>"));
    assert_eq!(refusal(&written).unwrap().unwrap(), r);
    assert!(refusal(PATCH).is_none(), "a patch is no refusal");
}

#[test]
fn a_refusal_gives_a_reason() {
    for empty in [
        "This cannot be done, because:\n>\n",
        "This cannot be done, because:\n>   \n>\n",
    ] {
        let e = refusal(empty).unwrap().unwrap_err();
        assert!(e[0].message.contains("a description needs text"), "{e:?}");
    }
    let e = refusal("This cannot be done, because:\n")
        .unwrap()
        .unwrap_err();
    assert!(e[0].message.contains("expected a description"), "{e:?}");
    // Text after the reason is not dropped without a word.
    let e = refusal(&format!("{NO}\nI hope this helps.\n"))
        .unwrap()
        .unwrap_err();
    assert!(e[0].message.contains("the end of the refusal"), "{e:?}");
}

#[test]
fn a_very_long_reason_is_kept_whole() {
    let line = "why ".repeat(500);
    let reason = vec![line.trim_end(); 500].join("\n");
    assert!(reason.len() > 900_000);
    let r = Refusal {
        elements: vec![],
        reason,
    };
    let written = print(&r).unwrap();
    let reply = format!("Let me see.\nAnswer to qed:\n{written}");
    assert_eq!(refusal(&extract(&reply)).unwrap().unwrap(), r);
}

#[test]
fn a_refusal_names_only_what_the_model_has() {
    let shop = text::parse(SHOP).unwrap();
    assert!(refusal_of(NO, &shop, &[]).unwrap().is_ok());
    let wrong = NO.replace("Customer", "Custommer");
    let e = refusal_of(&wrong, &shop, &[]).unwrap().unwrap_err();
    assert_eq!(e.len(), 1);
    assert!(e[0].message.contains("Shop has no Custommer"), "{e:?}");
    assert_eq!((e[0].pos.line, e[0].pos.column), (1, 34));
}

#[test]
fn applied_as_a_patch_it_says_what_it_is() {
    let e = applied(NO);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(
        e[0].contains("not a patch but an answer that says no: it cannot be done to Order and Customer, because: The model says nothing of it."),
        "{e:?}"
    );
}

#[test]
fn the_first_delimiter_line_ends_the_free_text() {
    for free in [
        "",
        "The customer goes.\n",
        // Not the delimiter: more is on the line, or less.
        "I end with \"Answer to qed:\" and my answer.\n> Answer to qed:\n**Answer to qed:**\n",
        // A draft in the free text is no answer.
        "First idea:\n\n```\nPatch for Shop, version 1.\n\nRemove Order.\n```\nNo: orders stay.\n",
        "This cannot be done, because:\n> it seems so at first.\nBut it can.\n",
    ] {
        for delimiter in ["Answer to qed:", "  Answer to qed: \t"] {
            for answer in [PATCH, NO] {
                let reply = format!("{free}{delimiter}\n{answer}");
                assert_eq!(extract(&reply), answer, "{reply}");
                assert_eq!(extract(&reply.replace('\n', "\r\n")), answer, "{reply}");
                let fenced = format!("{free}{delimiter}\n\n```tpatch\n{answer}```\nDone.\n");
                assert_eq!(extract(&fenced), answer, "{fenced}");
            }
        }
    }
    // The delimiter written too early: what follows is the answer, whatever
    // it is, and it does not read.
    let early = format!("Answer to qed:\nSo I think that\nAnswer to qed:\n{PATCH}");
    assert!(extract(&early).starts_with("So I think"));
    assert!(!applied(&extract(&early)).is_empty());
    assert_eq!(extract("Thinking.\nAnswer to qed:"), "\n", "no answer");
}

#[test]
fn without_a_delimiter_the_answer_is_found_as_before() {
    for answer in [PATCH, NO] {
        assert_eq!(extract(answer), answer);
        let reply = format!("Here it is:\n\n```tpatch\n{answer}```\n\nIt does what was asked.");
        assert_eq!(extract(&reply), answer);
    }
    // A sentence that begins like an answer is none.
    let reply = format!("This cannot be done in one step, so:\nPatch for Shop follows.\n{PATCH}");
    assert_eq!(extract(&reply), PATCH);
    // A header that is not quite one is still read, to say what is wrong.
    assert_eq!(
        extract("Here:\nPatch for Shop version 1.\nRemove Customer.\n"),
        "Patch for Shop version 1.\nRemove Customer.\n"
    );
}

/// Of two answers none is chosen: reading them says where the second is.
#[test]
fn two_answers_are_refused() {
    for (first, then) in [(PATCH, PATCH), (PATCH, NO), (NO, PATCH), (NO, NO)] {
        for reply in [
            format!("{first}{then}"),
            format!("Answer to qed:\n{first}\n{then}"),
            format!("```\n{first}```\nIt's this, or rather:\n```\n{then}```\n"),
            format!("Answer to qed:\n```\n{first}```\nor\n```\n{then}```\n"),
        ] {
            let answer = extract(&reply);
            let errors = applied(&answer);
            let line = first.lines().count() + 1;
            let last = errors.last().unwrap_or_else(|| panic!("read: {reply}"));
            assert!(last.contains("a second answer begins here"), "{errors:?}");
            assert!(
                last.contains(&format!("line {line}"))
                    || last.contains(&format!("line {}", line + 1)),
                "{errors:?}"
            );
            assert_eq!(errors.len(), 1, "{errors:?}");
            if let Some(r) = refusal(&answer) {
                assert!(r.unwrap_err()[0].message.contains("a second answer"));
            }
        }
    }
    // The errors of the first are told too.
    let e = applied(&format!(
        "Patch for Shop, version 1.\n\nRemove from an Order:\n  total\n{NO}"
    ));
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(e[0].contains("line 4"), "{e:?}");
}

#[test]
fn completion_offers_both_answers() {
    let words = |t: &str, line, column| -> Vec<String> {
        let all = expected_at(t, line, column, true);
        all.iter()
            .filter_map(|e| match e {
                text::syntax::Expected::Word(w) => Some(w.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(words("", 1, 1), ["Patch", "This"]);
    assert_eq!(words("This ", 1, 6), ["cannot"]);
    assert!(words("This cannot be done ", 1, 21).contains(&"to".to_string()));
    assert_eq!(reply::DELIMITER, "Answer to qed:");
}

#[test]
fn an_answer_as_json_is_found_and_never_chosen() {
    let json = r#"{"refusal": null, "patch": {"model": "M"}}"#;
    let words = "Patch for M, version 1.\n\nRemove A.\n";
    let found = reply::extract(&format!("So:\n```json\n{json}\n```\nDone.\n"));
    assert_eq!(found, format!("{json}\n"));
    // An object that is no answer is part of the free text.
    for free in ["{\"a\": 1}", "{ int x; }"] {
        assert_eq!(reply::extract(&format!("{free}\n{words}")), words);
    }
    // Two answers are both given, for reading them to refuse.
    let both = reply::extract(&format!("{json}\n{words}"));
    assert!(both.contains(json) && both.contains("Remove A."), "{both}");
    // JSON cut short is given as it is.
    assert_eq!(reply::extract("{\"patch\": {\"mo"), "{\"patch\": {\"mo\n");
}
