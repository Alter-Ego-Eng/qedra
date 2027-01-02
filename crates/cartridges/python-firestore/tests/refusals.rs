//! What Firestore cannot hold, answer or enforce is refused, with the reason.

mod common;

use common::{BASE, file, generate_with, profile, refusal};

/// What a query gives beside its answers, and its parameters, are refused
/// where no method could give or take them.
#[test]
fn what_is_beside_answers_and_asked_is_checked() {
    let m = "Model M, version 1.\n\nA House has:\n  - code: identifier\n\nA Visit has:\n  - code: identifier\n  - day: date\n\nAssociation Visits:\n  - visits: list of Visit\n  - house: House\n";
    for (query, reason) in [
        (
            "Query hosted:\n  each Visit with its house, ordered by the day, in pages of at most 5.",
            "a document beside answers in pages",
        ),
        (
            "Query hosted:\n  each Visit with its house such that the code is equal to \"a\" or the code is equal to \"b\".",
            "a document beside answers merged",
        ),
    ] {
        let r = refusal(&format!("{m}\n{query}\n"), "");
        assert!(r.contains(reason), "{query}: {r}");
    }
}

/// What a transformation cannot see is checked by the cartridge: a name
/// Firestore could not write, and a class inside itself.
#[test]
fn names_and_rounds_are_refused() {
    let m = "Model M, version 1.\n\nA Note has:\n  - code: identifier\n";
    let round = "Model M, version 1.\n\nA Folder has:\n  - code: identifier\n  - drawers: list of Drawer\n\nA Drawer has:\n  - code: identifier\n  - folders: list of Folder\n";
    for (model, settings, reason) in [
        (m, "claim = \"two words\"\n", "`two words` is not a name"),
        (
            m,
            "[firestore.roles.\"two words\"]\nread = [\"Note\"]\n",
            "`two words` is not a role name",
        ),
        (round, "", "the class is composed in itself"),
    ] {
        let r = refusal(model, settings);
        assert!(r.contains(reason), "{settings}: {r}");
    }
}

/// The rights a store could not enforce are refused, each with its reason.
#[test]
fn rights_a_store_cannot_enforce_are_refused() {
    let classes = "Model M, version 1.\n\nA Member has:\n  - code: identifier\n  - user: text of at most 40 characters\n  - rate: measure in metres with 2 decimals from 0 to 9\n\nA Team has:\n  - code: identifier\n  - members: list of Member\n\nA Note has:\n  - code: identifier\n";
    let editor = |such: &str| {
        format!(
            "An Editor is an actor, held by:\n  - the user of each member of the members of a Team{such}\n"
        )
    };
    let team = format!("{}\nAn Editor may read a Team.\n", editor(""));
    for (rest, settings, reason) in [
        (
            team.clone(),
            "clients = \"read\"\n",
            "clients cannot read under rules",
        ),
        (
            team.clone(),
            "[firestore.roles.editor]\nread = [\"Note\"]\n",
            "remove `[firestore.roles]`",
        ),
        (
            format!("{}\nAn Editor may read a Note.\n", editor("")),
            "",
            "Editor is held neither on a Note, nor on an object it is in",
        ),
        (
            format!(
                "{team}\nAn Editor may query the notes coded.\n\nQuery notes coded with wanted (text of at most 40 characters):\n  each Note such that the code is equal to the wanted.\n"
            ),
            "",
            "Editor is held neither on what the query is asked about",
        ),
        (
            format!(
                "{}\nAn Editor may read a Team.\n",
                editor(" such that the rate of the member is greater than 1.5")
            ),
            "",
            "not a conjunction of values of the element equal to literals",
        ),
    ] {
        let r = refusal(&format!("{classes}\n{rest}"), settings);
        assert!(r.contains(reason), "{rest}: {r}");
        assert!(!r.contains("add `[firestore.roles.NAME]`"), "{r}");
    }
    // A literal is in the decimals of the field it is compared with.
    let text = format!(
        "{classes}\n{}\nAn Editor may read a Team.\n",
        editor(" such that the rate of the member is equal to 1.5")
    );
    let out = generate_with(&text, Some(&profile(BASE))).unwrap();
    let access = file(&out, "m_firestore/access.py");
    let held: Vec<&str> = access.lines().filter(|l| l.contains("\"rate\"")).collect();
    assert!(
        held.len() == 1 && held[0].contains("(\"rate\", 1.5"),
        "{held:?}"
    );
}

/// Who creates an object is known only where rights name callers, and only
/// of documents.
#[test]
fn creators_need_rights_and_documents() {
    let note = "Model M, version 1.\n\nA Note has:\n  - code: identifier\n  - author: text of at most 40 characters, the caller who creates it\n";
    let r = refusal(note, "");
    assert!(
        r.contains("only when the model says who may do what"),
        "{r}"
    );
    let inside = "Model M, version 1.\n\nA Mark has:\n  - author: text of at most 40 characters, the caller who creates it\n\nA Note has:\n  - code: identifier\n  - mark: Mark\n";
    let r = refusal(inside, "");
    assert!(r.contains("only a document says who created it"), "{r}");
}
