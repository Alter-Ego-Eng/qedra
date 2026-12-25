//! Actors and rights (roadmap step 36): the sentences, their IR, their
//! canonical text, what the resolver refuses, and patches
//! (`docs/research/roles.md`).

use tuml::tuml as text;

const MODEL: &str = "Model Teams, version 1.

A TeamRole is one of: Owner, Editor, Viewer.

A Member has:
  - user: text of at most 40 characters
  - role: TeamRole, initially Viewer

A Team has:
  - code: text of exactly 20 characters
  - members: list of Member

A Space has:
  - user: text of at most 40 characters

A Project has:
  - title: text of at most 80 characters

Association TeamProjects:
  - team: optional Team
  - projects: list of Project

Query team projects with wanted (Team):
  each Project such that the team is equal to the wanted.

Query projects named with wanted (text of at most 40 characters):
  each Project such that the title is equal to the wanted.

A Viewer is an actor, held by:
> Reads a team's projects.
  - the user of each member of the members of a Team such that the role of the member is equal to Viewer

An Editor is an actor and a kind of Viewer, held by:
  - the user of each member of the members of a Team such that the role of the member is equal to Editor
  - the user of a Space

A User is an actor, held by:
  - every caller

An Administrator is an actor.
> Named by the caller's credentials.

A Viewer may read a Project of its team.
> Members read.

An Editor may create, change and delete a Project of its team.

A Viewer may read a Member.

An Administrator may delete a Team.

A Viewer may query the team projects.

A User may query the projects named with the caller as the wanted.
";

#[test]
fn actors_and_rights_are_in_the_ir() {
    let m = text::parse(MODEL).unwrap();
    let names: Vec<&str> = m.actors.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Viewer", "Editor", "User", "Administrator"]);
    let editor = &m.actors[1];
    assert_eq!(editor.general.as_deref(), Some("Viewer"));
    assert_eq!(editor.holders.len(), 2);
    let member = &editor.holders[0];
    assert_eq!(member.class.as_deref(), Some("Team"));
    assert_eq!(member.list.as_deref(), Some("Team.members"));
    assert_eq!(member.user.as_deref(), Some("Member.user"));
    assert_eq!(member.element.as_deref(), Some("member"));
    assert!(member.condition.is_some());
    assert!(m.actors[2].holders[0].class.is_none());
    assert!(m.actors[3].holders.is_empty());
    let write = m
        .rights
        .iter()
        .find(|r| r.id == "right.Editor.Project.team")
        .unwrap();
    assert_eq!(write.actions, ["create", "change", "delete"]);
    assert_eq!(write.owner_end.as_deref(), Some("TeamProjects.team"));
    let mine = m.rights.last().unwrap();
    assert_eq!(mine.query.as_deref(), Some("query.projectsNamed"));
    assert_eq!(mine.caller.as_deref(), Some("wanted"));
    assert_eq!(m.rights.len(), 6);
}

#[test]
fn the_sentences_are_printed_as_written() {
    let m = text::parse(MODEL).unwrap();
    assert_eq!(text::print(&m).unwrap(), MODEL);
    assert_eq!(text::format(MODEL).unwrap(), MODEL);
}

fn refused(from: &str, to: &str) -> String {
    assert!(MODEL.contains(from), "{from}");
    text::parse(&MODEL.replace(from, to))
        .unwrap_err()
        .to_string()
}

#[test]
fn wrong_rights_are_refused_with_the_reason() {
    let e = refused(
        "An Administrator may delete a Team.",
        "An Administrator may approve a Team.",
    );
    assert!(e.contains("approve"), "{e}");
    let e = refused(
        "An Administrator may delete a Team.",
        "A Manager may delete a Team.",
    );
    assert!(e.contains("Manager"), "{e}");
    let e = refused(
        "A Viewer may read a Member.",
        "A Viewer may read a Member.\n\nA Viewer may read a Member.",
    );
    assert!(e.contains("already has a right"), "{e}");
    let e = refused(
        "An Editor is an actor and a kind of Viewer,",
        "An Editor is an actor and a kind of Reader,",
    );
    assert!(e.contains("Reader"), "{e}");
    let e = refused("  - the user of a Space\n", "  - the role of a Member\n");
    assert!(e.contains("role"), "{e}");
}

#[test]
fn patches_add_and_remove_actors_and_rights() {
    let add = "Patch for Teams, version 1.

Add:
  An Auditor is an actor.
  An Auditor may read a Project.
";
    let m = tuml::apply(MODEL, add).unwrap();
    assert_eq!(m.actors.len(), 5);
    assert!(m.rights.iter().any(|r| r.id == "right.Auditor.Project"));
    let remove = "Patch for Teams, version 1.

Remove Administrator.
";
    let m = tuml::apply(MODEL, remove).unwrap();
    assert_eq!(m.actors.len(), 3);
    assert!(m.rights.iter().all(|r| r.actor != "Administrator"));
}

/// A part is of the team its whole is of, however many levels up; the end
/// is the nearest whole's that has one of the name.
#[test]
fn a_right_on_a_part_reaches_an_end_of_its_wholes() {
    let model = MODEL
        .replace(
            "A Project has:\n",
            "A Comment has:\n  - text: text of at most 80 characters\n\nA Revision has:\n  - note: text of at most 80 characters\n  - comments: list of Comment\n\nA Project has:\n  - revisions: list of Revision\n",
        )
        .replace(
            "A Viewer may read a Member.\n",
            "A Viewer may read a Member.\n\nA Viewer may read a Revision of its team.\n\nA Viewer may read a Comment of its team.\n",
        );
    let m = text::parse(&model).unwrap();
    for class in ["Revision", "Comment"] {
        let right = m
            .rights
            .iter()
            .find(|r| r.class.as_deref() == Some(class))
            .unwrap();
        assert_eq!(right.owner_end.as_deref(), Some("TeamProjects.team"));
    }
    assert_eq!(text::parse(&text::print(&m).unwrap()).unwrap(), m);
    // A name no whole has: the ends that exist are offered.
    let wrong = model.replace("a Comment of its team", "a Comment of its owner");
    let said = text::parse(&wrong).unwrap_err().to_string();
    assert!(said.contains("a part of"), "{said}");
}

/// A query about an object asks at its ends, named as for a class; a query's
/// own name may hold an `of`.
#[test]
fn a_right_on_a_query_names_an_end_of_what_it_is_about() {
    let model = MODEL
        .replace(
            "A Project has:\n",
            "A Revision has:\n  - note: text of at most 80 characters\n\nA Project has:\n  - revisions: list of Revision\n",
        )
        .replace(
            "A Viewer is an actor",
            "Query revisions of note for a Project with wanted (text of at most 80 characters):\n  each revision of the revisions such that the note of the revision is equal to the wanted.\n\nA Viewer is an actor",
        )
        + "\nA Viewer may query the revisions of note of its team.\n";
    let m = text::parse(&model).unwrap();
    let right = m.rights.last().unwrap();
    assert_eq!(right.id, "right.Viewer.query.revisionsOfNote.team");
    assert_eq!(right.query.as_deref(), Some("query.revisionsOfNote"));
    assert_eq!(right.owner_end.as_deref(), Some("TeamProjects.team"));
    let printed = text::print(&m).unwrap();
    assert!(printed.contains("may query the revisions of note of its team.\n"));
    assert_eq!(text::parse(&printed).unwrap(), m);
}

/// `, the caller who creates it` ends an attribute's line, in place of an
/// initial value.
#[test]
fn an_attribute_holds_who_created_the_object() {
    let line = "  - author: text of at most 40 characters, the caller who creates it\n";
    let model = MODEL.replace("A Project has:\n", &format!("A Project has:\n{line}"));
    let m = text::parse(&model).unwrap();
    let project = m.classes.iter().find(|c| c.id == "Project").unwrap();
    assert!(project.attrs[0].creator && !project.attrs[1].creator);
    let printed = text::print(&m).unwrap();
    assert!(printed.contains(line), "{printed}");
    assert_eq!(text::parse(&printed).unwrap(), m);
    let wrong = model.replace("who creates it", "who made it");
    assert!(text::parse(&wrong).is_err());
}
