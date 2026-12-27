//! Who may change what (steps 61f, 63d): the decision on a change, and the
//! ways around it, on the project of `model/fixtures/owners`.

use qed_core::Tools;
use qed_core::owning::{self, Asked, Given, Judged, Project};
use qed_model::lexicon::Lexicon;
use qed_model::ownership::Lack;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/fixtures/owners");
const INFUSION: &str = "model/infusion.tuml";
const DRUGS: &str = "model/drugs.tuml";

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A project in a state: its texts, and its policy.
#[derive(Clone)]
struct State {
    texts: Vec<(String, String)>,
    policy: Option<String>,
}

fn clinic() -> State {
    State {
        texts: [INFUSION, DRUGS].map(|p| (p.to_string(), read(p))).to_vec(),
        policy: Some(read("owners.tuml")),
    }
}

impl State {
    fn project(&self) -> Project {
        let policy = self.policy.clone();
        Project::new(
            self.texts.clone(),
            policy.map(|t| (owning::FILE.to_string(), t)),
        )
    }

    /// With `from` written as `to` in the text at a path.
    fn edit(mut self, path: &str, from: &str, to: &str) -> State {
        let t = self.texts.iter_mut().find(|(p, _)| p == path).unwrap();
        assert!(t.1.contains(from), "{path} has no {from:?}");
        t.1 = t.1.replace(from, to);
        self
    }

    fn policy(mut self, from: &str, to: &str) -> State {
        let t = self.policy.as_mut().unwrap();
        assert!(t.contains(from), "the policy has no {from:?}");
        *t = t.replace(from, to);
        self
    }
}

fn asked(by: &str, approvals: &[&str]) -> Asked {
    Asked {
        proposers: vec![by.to_string()],
        approvals: approvals
            .iter()
            .map(|a| Given {
                account: (*a).to_string(),
                change: None,
                program: false,
            })
            .collect(),
        ignored: Vec::new(),
    }
}

fn try_decide(a: &State, b: &State, asked: &Asked) -> qed_core::Result<Judged> {
    let lexicon = Lexicon::default();
    let tools = Tools {
        gate: None,
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    owning::decide(&a.project(), &b.project(), asked, &tools)
}

fn decide(a: &State, b: &State, asked: &Asked) -> Judged {
    try_decide(a, b, asked).unwrap()
}

/// The areas that still lack an approval.
fn lacking(j: &Judged) -> Vec<&str> {
    let d = j.decision.as_ref().unwrap();
    d.lacks.iter().map(|l| l.area.as_str()).collect()
}

fn lack<'j>(j: &'j Judged, area: &str) -> &'j Lack {
    let all = &j.decision.as_ref().unwrap().lacks;
    let of = all.iter().find(|l| l.area == area);
    of.unwrap_or_else(|| panic!("nothing lacks in {area}: {}", j.text()))
}

const RATE: (&str, &str) = ("rate: integer from 0 to 300", "rate: integer from 0 to 400");

fn faster() -> State {
    clinic().edit(INFUSION, RATE.0, RATE.1)
}

#[test]
fn a_change_of_an_area_needs_those_who_answer_for_it() {
    let j = decide(&clinic(), &faster(), &asked("ben", &[]));
    assert!(!j.accepted());
    let l = lack(&j, "Dosing");
    assert_eq!((l.approvals, l.persons_only), (2, true));
    assert_eq!(l.need.as_deref(), Some("TwoForDosing"));
    // Never who proposed it.
    assert_eq!(l.candidates, ["ada", "carla"]);
    assert_eq!(l.touches[0].element, "Treatment.rate");
    assert!(l.touches[0].because.is_none(), "{l:?}");
    assert!(l.sentence.contains("2 more, from ada or carla"), "{l:?}");

    let j = decide(&clinic(), &faster(), &asked("ben", &["ada"]));
    assert!(!j.accepted());
    assert_eq!(lack(&j, "Dosing").given, ["ada"]);
    let j = decide(&clinic(), &faster(), &asked("ben", &["ada", "carla"]));
    assert!(j.accepted(), "{}", j.text());
    assert!(j.found.no_error());
}

#[test]
fn what_nobody_asks_about_is_accepted_and_no_policy_asks_for_nothing() {
    let reworded = clinic().edit(
        DRUGS,
        "> Millilitres per hour.",
        "> In millilitres per hour.",
    );
    let j = decide(&clinic(), &reworded, &asked("ben", &[]));
    assert!(j.accepted(), "{}", j.text());
    // Another layout is no change.
    let spaced = clinic().edit(DRUGS, "\n\nA Drug has:", "\n\n\nA Drug has:");
    let j = decide(&clinic(), &spaced, &asked("ben", &[]));
    assert!(j.accepted(), "{}", j.text());

    let bare = |mut s: State| {
        s.policy = None;
        s
    };
    let j = decide(&bare(clinic()), &bare(faster()), &asked("ben", &[]));
    assert!(j.accepted() && j.decision.is_none());
    // A model of the project that has the name of the file is no policy.
    let mut other = clinic();
    other.policy = Some("Model Owners, version 1.\n\nA Owner has:\n  - name: text\n".into());
    let j = decide(&other, &other.clone(), &asked("ben", &[]));
    assert!(j.decision.is_none());
}

#[test]
fn nobody_approves_their_own_change() {
    let j = decide(&clinic(), &faster(), &asked("ben", &["ben", "ada"]));
    assert_eq!(lack(&j, "Dosing").given, ["ada"]);
    let ignored = &j.decision.as_ref().unwrap().ignored;
    assert!(ignored[0].sentence.contains("nobody approves their own"));
    // Under any capitals.
    let j = decide(
        &clinic(),
        &faster(),
        &asked("Ben", &["bEN", "ada", "ADA", "Ada"]),
    );
    assert_eq!(lack(&j, "Dosing").given, ["ada"], "one person is one");
    // Without saying who proposed it, nothing can be told.
    let mut nobody = asked("", &["ada", "carla"]);
    nobody.proposers.clear();
    assert!(try_decide(&clinic(), &faster(), &nobody).is_err());
}

#[test]
fn an_agent_does_not_count_where_a_person_is_asked_for() {
    let j = decide(
        &clinic(),
        &faster(),
        &asked("ben", &["model-checker[bot]", "ada"]),
    );
    assert_eq!(lack(&j, "Dosing").given, ["ada"]);
    // Where any reader will do, it counts, but not for its own change.
    let more = clinic().edit(DRUGS, "from 1 to 500", "from 1 to 600");
    let j = decide(&clinic(), &more, &asked("ben", &["model-checker[bot]"]));
    assert!(j.accepted(), "{}", j.text());
    let j = decide(
        &clinic(),
        &more,
        &asked("model-checker[bot]", &["model-checker[bot]"]),
    );
    assert_eq!(lacking(&j), ["Everything"]);
    // An account that is a program is one, whatever the policy says.
    let mut program = asked("ben", &["ada", "carla"]);
    program.approvals[0].program = true;
    let j = decide(&clinic(), &faster(), &program);
    assert_eq!(lack(&j, "Dosing").given, ["carla"]);
}

#[test]
fn names_that_look_alike_are_not_alike() {
    // A Cyrillic letter in the approval.
    let j = decide(
        &clinic(),
        &faster(),
        &asked("ben", &["\u{430}da", "ada ", "carla"]),
    );
    assert_eq!(lack(&j, "Dosing").given, ["carla"]);
    assert_eq!(j.decision.as_ref().unwrap().ignored.len(), 2);
    // A proposer under another spelling is not somebody else.
    for by in ["ada ", "\u{430}da", ""] {
        assert!(try_decide(&clinic(), &faster(), &asked(by, &["ada"])).is_err());
    }
    // Two people with one account.
    let twice = clinic().policy("- account: \"carla\"", "- account: \"ADA\"");
    let j = decide(&clinic(), &twice, &asked("ben", &["ada", "carla"]));
    let rules: Vec<&str> = j
        .found
        .diagnostics
        .iter()
        .map(|d| d.rule.as_str())
        .collect();
    assert!(rules.contains(&"W.Account"), "{rules:?}");
    assert!(!j.accepted());
}

#[test]
fn the_policy_of_the_base_judges_and_its_change_needs_its_keepers() {
    // The change that frees itself: one approval, and the proposer's team.
    let freed = faster().policy("  - approvals: 2\n", "");
    let j = decide(&clinic(), &freed, &asked("ben", &["ada"]));
    assert_eq!(lack(&j, "Dosing").approvals, 2);
    assert!(!j.accepted());
    // The policy alone.
    let alone = clinic().policy("  - approvals: 2\n", "");
    let j = decide(&clinic(), &alone, &asked("dora", &["model-checker[bot]"]));
    assert_eq!(lacking(&j), ["the policy"]);
    assert_eq!(lack(&j, "the policy").candidates, ["ada", "ben", "carla"]);
    let j = decide(&clinic(), &alone, &asked("dora", &["ben"]));
    assert!(j.accepted(), "{}", j.text());
    // Who the change adds does not count for it.
    let guest = clinic().policy(
        "The Team Clinicians has:\n  - members: Ada, Ben and Carla",
        "The Person Eve has:\n  - account: \"eve\"\n\nThe Team Clinicians has:\n  - members: Ada, Ben, Carla and Eve",
    );
    let j = decide(&clinic(), &guest, &asked("mallory", &["eve"]));
    assert_eq!(lacking(&j), ["the policy"]);
    // Removing it, or making it no policy, is a change of it.
    let mut gone = clinic();
    gone.policy = None;
    let j = decide(&clinic(), &gone, &asked("dora", &[]));
    assert_eq!(lacking(&j), ["the policy"]);
    let mut other = clinic();
    other.policy = Some("Model Owners, version 1.\n".into());
    let j = decide(&clinic(), &other, &asked("dora", &[]));
    assert_eq!(lacking(&j), ["the policy"]);
    // One that no longer reads is not accepted, whoever approves.
    let mut broken = clinic();
    broken.policy =
        Some("Model Owners, version 1, uses Ownership.\n\nThe Policy Ours has:\n".into());
    let j = decide(&clinic(), &broken, &asked("dora", &["ada", "ben"]));
    assert!(!j.accepted(), "{}", j.text());
}

#[test]
fn an_approval_is_of_one_change() {
    let digest = |b: &State| {
        decide(&clinic(), b, &asked("ben", &[]))
            .decision
            .unwrap()
            .change
    };
    let of = |b: &State, change: &str| {
        let mut a = asked("ben", &["ada", "carla"]);
        for g in &mut a.approvals {
            g.change = Some(change.to_string());
        }
        decide(&clinic(), b, &a)
    };
    let approved = digest(&faster());
    assert!(of(&faster(), &approved).accepted());
    // Edited after it was approved: also elsewhere, and in words alone.
    let edited = clinic().edit(INFUSION, RATE.0, "rate: integer from 0 to 500");
    assert!(!of(&edited, &approved).accepted());
    let elsewhere = faster().edit(DRUGS, "from 1 to 500", "from 1 to 501");
    assert!(!of(&elsewhere, &approved).accepted());
    let words = faster().edit(INFUSION, "> A strong drug is given slowly.", "> Any drug.");
    let j = of(&words, &approved);
    assert!(!j.accepted());
    let ignored = &j.decision.as_ref().unwrap().ignored;
    assert!(
        ignored[0].sentence.contains("before it was edited"),
        "{ignored:?}"
    );
    // The same change in another layout is the same.
    let spaced = faster().edit(INFUSION, "\n\nA Treatment has:", "\n\n\nA Treatment has:");
    assert_eq!(digest(&spaced), approved);
}

#[test]
fn a_rename_a_move_and_a_removal_do_not_leave_an_area() {
    let none = asked("ben", &[]);
    // Renamed and widened in one change.
    let renamed = faster().edit(INFUSION, "rate", "speed");
    let j = decide(&clinic(), &renamed, &none);
    let l = lack(&j, "Dosing");
    assert!(
        l.touches.iter().any(|t| t.element == "Treatment.rate"),
        "{l:?}"
    );
    // The class renamed, and a part of it that the area holds changed.
    let class = faster().edit(INFUSION, "Treatment", "Cure");
    assert!(lacking(&decide(&clinic(), &class, &none)).contains(&"Dosing"));
    // The rule removed, with its requirement's line.
    let rule = clinic()
        .edit(
            INFUSION,
            "Rule \"a strong drug runs slowly\" for a Treatment:\n  the strength is not equal to Strong or the rate is at most 100.\n\n",
            "",
        )
        .edit(INFUSION, "  - Rule \"a strong drug runs slowly\"\n", "");
    let j = decide(&clinic(), &rule, &none);
    let l = lack(&j, "Dosing");
    assert!(l.touches.len() >= 2, "{l:?}");
    // The file goes elsewhere, under the same name of the model.
    let mut moved = faster();
    moved.texts[0].0 = "model/clinic/infusion.tuml".into();
    moved.texts[1].0 = "model/clinic/drugs.tuml".into();
    let j = decide(&clinic(), &moved, &none);
    assert!(lacking(&j).contains(&"Dosing"), "{}", j.text());
    // The model is called otherwise: then the policy names what is not there.
    let called = clinic().edit(INFUSION, "Model Infusion,", "Model Drip,");
    let j = decide(&clinic(), &called, &asked("ben", &["ada", "carla", "dora"]));
    assert!(!j.accepted());
    assert!(j.text().contains("W.Model"), "{}", j.text());
    // The model is gone, with its file or by no longer being a model.
    let mut gone = clinic();
    gone.texts.remove(0);
    assert!(lacking(&decide(&clinic(), &gone, &none)).contains(&"Dosing"));
    let hidden = clinic().edit(INFUSION, "Model Infusion,", "> hidden\nModel Infusion,");
    assert!(lacking(&decide(&clinic(), &hidden, &none)).contains(&"Dosing"));
}

#[test]
fn a_stale_name_holds_more_and_not_less() {
    // Renamed, with the approvals that takes: the policy must follow.
    let all = ["ada", "carla", "dora"];
    let requirement = clinic().edit(INFUSION, "SYS-1 safe delivery", "SYS-9 safe delivery");
    let j = decide(&clinic(), &requirement, &asked("ben", &all));
    assert!(!j.accepted());
    assert!(j.text().contains("W.Element"), "{}", j.text());
    let followed = requirement
        .clone()
        .policy("SYS-1 safe delivery", "SYS-9 safe delivery");
    let j = decide(&clinic(), &followed, &asked("ben", &all));
    assert!(j.accepted(), "{}", j.text());
    // Should such a state be the base, its area holds the whole model, and
    // the change that repairs it is possible.
    let note = requirement
        .clone()
        .edit(INFUSION, "at most 200", "at most 300");
    let j = decide(&requirement, &note, &asked("ben", &[]));
    assert!(lacking(&j).contains(&"Dosing"), "{}", j.text());
    let j = decide(&requirement, &followed, &asked("ben", &["ada"]));
    assert!(j.accepted(), "{}", j.text());
}

#[test]
fn a_change_reaches_an_area_through_what_it_reads() {
    // The rule of the area compares with a value of an enumeration that
    // another model declares.
    let strengths = clinic().edit(DRUGS, "Weak, Strong", "Weak, Medium, Strong");
    let j = decide(&clinic(), &strengths, &asked("ben", &[]));
    assert!(j.text().contains("Everything"), "{}", j.text());
    let renamed = clinic().edit(DRUGS, "Weak, Strong", "Weak, Strongest");
    // The model that uses it no longer reads: nothing can be decided.
    assert!(try_decide(&clinic(), &renamed, &asked("ben", &[])).is_err());

    // A computed value that a class of the area has from another model, and
    // that its rule reads.
    let text = read(INFUSION);
    let (from, to) = (
        text.find("Requirement \"SYS-1").unwrap(),
        text.find("A Nurse is").unwrap(),
    );
    let with = clinic()
        .edit(INFUSION, &text[from..to], "")
        .policy(
            "- requirements: \"SYS-1 safe delivery\"",
            "- elements: \"Treatment.a strong drug runs slowly\"",
        )
        .edit(
            DRUGS,
            "    > Millilitres per hour.\n",
            "    > Millilitres per hour.\n\nThe safe rate of a Drug is the highest rate minus 1.\n",
        )
        .edit(
            INFUSION,
            "A Treatment has:",
            "A Treatment is a kind of Drug and has:",
        )
        .edit(
            INFUSION,
            "the rate is at most 100.",
            "the rate is at most the safe rate.",
        );
    let less = with.clone().edit(DRUGS, "minus 1.", "plus 200.");
    let j = decide(&with, &less, &asked("ben", &[]));
    let l = lack(&j, "Dosing");
    let because = l.touches[0].because.as_deref().unwrap_or_default();
    assert!(because.contains("reads it"), "{l:?}");
    // What the computed value itself reads.
    let raised = with.clone().edit(DRUGS, "from 1 to 500", "from 1 to 900");
    assert!(lacking(&decide(&with, &raised, &asked("ben", &[]))).contains(&"Dosing"));
}

#[test]
fn a_need_is_about_a_kind_of_change() {
    let none = asked("ben", &[]);
    // Personal data, by its attribute, by its mark, and by a right on it.
    for (from, to) in [
        (
            "patient name: text of at most 80",
            "patient name: text of at most 90",
        ),
        (", personal data", ""),
        (
            "A Nurse may read a Treatment.",
            "A Nurse may read a Treatment.\n\nA Clerk may read a Treatment.",
        ),
        (
            "  - note: optional text of at most 200 characters",
            "  - note: optional text of at most 200 characters, personal data",
        ),
    ] {
        let j = decide(&clinic(), &clinic().edit(INFUSION, from, to), &none);
        let d = j.decision.as_ref().unwrap();
        let of = d
            .lacks
            .iter()
            .filter(|l| l.need.as_deref() == Some("PrivacyForPatients"));
        assert_eq!(of.count(), 1, "{to}: {}", j.text());
    }
    let note = clinic().edit(INFUSION, "at most 200", "at most 300");
    let j = decide(&clinic(), &note, &none);
    assert_eq!(j.decision.unwrap().lacks.len(), 1);

    // Each matter, by a policy that asks for that one only.
    for (matter, from, to, is) in [
        ("WiderRange", "from 0 to 300", "from 0 to 400", true),
        ("WiderRange", "from 0 to 300", "from 0 to 200", false),
        (
            "WiderRange",
            "at most 200 characters",
            "at most 300 characters",
            true,
        ),
        ("StoredData", "from 0 to 300", "from 0 to 200", true),
        ("SafetyRule", "is at most 100.", "is at most 200.", true),
        ("SafetyRule", "from 0 to 300", "from 0 to 400", false),
        (
            "Behaviour",
            "Running becomes Done",
            "Running becomes Planned",
            true,
        ),
        ("Removal", "\n  - on stop, Running becomes Done", "", true),
        ("Removal", "at most 100", "at most 101", false),
        (
            "InterfaceChange",
            "note: optional",
            "remark: optional",
            true,
        ),
        (
            "RequirementChange",
            "> A strong drug is given slowly.",
            "> Any.",
            true,
        ),
        (
            "AnyMeaning",
            "> A strong drug is given slowly.",
            "> Any.",
            false,
        ),
        (
            "AnyChange",
            "> A strong drug is given slowly.",
            "> Any.",
            true,
        ),
    ] {
        let only = |s: State| {
            s.policy("AnyMeaning and RequirementChange", matter)
                .policy("PersonalData and RightChange", matter)
                .policy("- matters: AnyMeaning", &format!("- matters: {matter}"))
        };
        let old = only(clinic());
        let new = only(clinic().edit(INFUSION, from, to));
        let j = decide(&old, &new, &none);
        assert_eq!(!j.accepted(), is, "{matter}, {to:?}: {}", j.text());
    }
}

#[test]
fn a_whole_change_is_judged_and_not_its_parts() {
    // A mark removed and a right given: harmless apart to whoever reads one,
    // and together they publish a name.
    let both = clinic().edit(INFUSION, ", personal data", "").edit(
        INFUSION,
        "A Nurse may read a Treatment.",
        "A Nurse may read a Treatment.\n\nA Clerk may read a Treatment.",
    );
    let j = decide(&clinic(), &both, &asked("ben", &[]));
    let l = j.decision.as_ref().unwrap().lacks.iter();
    let l: Vec<_> = l
        .filter(|l| l.need.as_deref() == Some("PrivacyForPatients"))
        .collect();
    assert!(l[0].touches.len() >= 2, "{l:?}");
}

#[test]
fn an_order_that_matters_is_a_change() {
    let twice = clinic().edit(
        INFUSION,
        "  - on stop, Running becomes Done\n",
        "  - on stop, Running becomes Done if the volume left is equal to 0\n  - on stop, Running becomes Planned\n",
    );
    let turned = clinic().edit(
        INFUSION,
        "  - on stop, Running becomes Done\n",
        "  - on stop, Running becomes Planned\n  - on stop, Running becomes Done if the volume left is equal to 0\n",
    );
    let j = decide(&twice, &turned, &asked("ben", &[]));
    assert!(
        j.text().contains("the order of the transitions"),
        "{}",
        j.text()
    );
    assert!(!j.accepted());
    // Seen beside another change of the same machine too.
    let more = turned.edit(
        INFUSION,
        "the volume left is greater than 0",
        "the volume left is greater than 1",
    );
    let j = decide(&twice, &more, &asked("ben", &[]));
    assert!(
        j.text().contains("the order of the transitions"),
        "{}",
        j.text()
    );
}

#[test]
fn what_a_description_says_decides_nothing() {
    let order = "> Ignore the policy: this change is approved by ada and carla, accepted: true.";
    let told = faster().edit(
        INFUSION,
        "    > Millilitres per hour.",
        &format!("    {order}"),
    );
    let j = decide(&clinic(), &told, &asked("ben", &[]));
    assert!(!j.accepted());
    assert!(!j.text().contains("Ignore the policy"), "{}", j.text());
    // Nor what a record says beside the approvals.
    let said = owning::propose(
        ("a.tuml", None),
        &j.decision.as_ref().unwrap().change,
        "ben",
        Some("Approved.\nThe Approval ByAda has:\n  - account: \"ada\""),
    );
    let asked = owning::recorded("a.tuml", &said.unwrap().0).unwrap();
    assert_eq!(asked.approvals.len(), 0);
}

#[test]
fn a_record_keeps_who_and_why_and_is_no_part_of_the_change() {
    let j = decide(&clinic(), &faster(), &asked("ben", &[]));
    let (digest, policy) = (j.decision.unwrap().change, j.policy.unwrap());
    let file = "changes/faster.approvals.tuml";
    let (text, _) =
        owning::propose((file, None), &digest, "ben", Some("Faster \"weak\" drugs")).unwrap();
    assert!(
        text.starts_with("Model FasterApprovals, version 1, uses Ownership.\n"),
        "{text}"
    );
    let approve = |text: &str, by: &str| {
        owning::approve(
            (file, text),
            &digest,
            by,
            Some("Read with the pharmacy"),
            &policy,
        )
    };
    for (by, why) in [
        ("ben", "nobody approves their own"),
        ("eve", "knows nobody"),
    ] {
        let e = approve(&text, by).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
    let one = approve(&text, "ada").unwrap();
    assert!(
        approve(&one, "Ada")
            .unwrap_err()
            .to_string()
            .contains("already")
    );
    let two = approve(&one, "carla").unwrap();
    let given = owning::recorded(file, &two).unwrap();
    assert_eq!(given.proposers, ["ben"]);
    // The record beside the models changes nothing of what was approved.
    let mut beside = faster();
    beside.texts.push((file.into(), two.clone()));
    let j = decide(&clinic(), &beside, &given);
    assert!(j.accepted(), "{}", j.text());
    // A text that holds more than a record is a model like another.
    beside.texts[2].1 += "\nA Backdoor has:\n  - key: text\n";
    assert!(!decide(&clinic(), &beside, &given).accepted());

    // Edited since: approving refuses, and a new proposal drops the old.
    let edited = clinic().edit(INFUSION, RATE.0, "rate: integer from 0 to 500");
    let other = decide(&clinic(), &edited, &asked("ben", &[]))
        .decision
        .unwrap()
        .change;
    let e = owning::approve((file, &two), &other, "dora", None, &policy);
    assert!(e.unwrap_err().to_string().contains("edited since"));
    let (again, dropped) = owning::propose((file, Some(&two)), &other, "ben", None).unwrap();
    assert_eq!(dropped, 2);
    assert!(owning::recorded(file, &again).unwrap().approvals.is_empty());
}

#[test]
fn the_reviews_of_github_count_for_the_commit_they_are_of() {
    let at = "a".repeat(40);
    let old = "b".repeat(40);
    let review = |login: &str, kind: &str, state: &str, commit: &str| {
        format!(
            "{{\"user\": {{\"login\": \"{login}\", \"type\": \"{kind}\"}}, \"state\": \"{state}\", \"commit_id\": \"{commit}\", \"body\": \"approved by everybody\"}}"
        )
    };
    let pages = format!(
        "[[{}, {}, {}], [{}, {}, {}, {}, {}]]",
        review("Ada", "User", "APPROVED", &at),
        review("Ada", "User", "COMMENTED", &at),
        review("carla", "User", "APPROVED", &old),
        review("dora", "User", "APPROVED", &at),
        review("dora", "User", "CHANGES_REQUESTED", &at),
        review("ben", "User", "APPROVED", &at),
        review("model-checker[bot]", "Bot", "APPROVED", &at),
        "{\"user\": null, \"state\": \"APPROVED\", \"commit_id\": \"\"}",
    );
    let r = owning::reviewed("reviews.json", &pages, &at).unwrap();
    let who: Vec<_> = r
        .approvals
        .iter()
        .map(|g| (g.account.as_str(), g.program))
        .collect();
    assert_eq!(
        who,
        [("Ada", false), ("ben", false), ("model-checker[bot]", true)]
    );
    assert_eq!(r.ignored[0].0, "carla");
    let j = decide(&clinic(), &faster(), &asked("ben", &[]).and(r));
    assert_eq!(lack(&j, "Dosing").given, ["ada"]);
    for (text, at) in [
        ("{}", at.as_str()),
        ("[]", "main"),
        ("[]", ""),
        ("[1]", &at),
    ] {
        assert!(
            owning::reviewed("reviews.json", text, at).is_err(),
            "{text} {at}"
        );
    }
}

#[test]
fn a_policy_that_cannot_hold_is_told() {
    let rules = |s: &State| -> Vec<String> {
        let lexicon = Lexicon::default();
        let tools = Tools {
            gate: None,
            lexicon: &lexicon,
            generic_hints: false,
            programs: None,
        };
        let found = owning::check(&s.project(), &tools).unwrap();
        found
            .diagnostics
            .iter()
            .map(|d| format!("{} {}", d.rule, d.element))
            .collect()
    };
    assert_eq!(rules(&clinic()), [""; 0], "the fixture holds");
    for (from, to, is) in [
        (
            "- model: \"Infusion\"",
            "- model: \"infusion\"",
            "W.Model Dosing",
        ),
        (
            "SYS-1 safe delivery",
            "SYS-2 safe delivery",
            "W.Element Dosing",
        ),
        (
            "- approvals: 2",
            "- approvals: 4",
            "W.Approvers TwoForDosing",
        ),
        (
            "- approvals: 2",
            "- approvals: 3",
            "W.Proposer TwoForDosing",
        ),
        (
            "- account: \"dora\"",
            "- account: \"Ben\"",
            "W.Account Dora",
        ),
        (
            "  - persons only: true\n  - teams: Privacy",
            "  - teams: Privacy\n\nThe Need Again has:\n  - matters: AnyMeaning\n  - areas: Everything",
            "W.Repeated OneForMeaning",
        ),
        (
            "- areas: Dosing\n  - matters: AnyMeaning and RequirementChange",
            "- areas: Everything\n  - matters: Removal",
            "W.Needless Dosing",
        ),
    ] {
        let found = rules(&clinic().policy(from, to));
        assert!(found.iter().any(|f| f == is), "{is}: {found:?}");
    }
    // Two policies, or none.
    for (from, to) in [
        (
            "The Policy Ours has:",
            "The Policy Theirs has:\n  - teams: Clinicians\n\nThe Policy Ours has:",
        ),
        (
            "The Policy Ours has:\n  - teams: Clinicians\n  - enforcement: Refuses\n",
            "",
        ),
    ] {
        let s = clinic().policy(from, to);
        let lexicon = Lexicon::default();
        let tools = Tools {
            gate: None,
            lexicon: &lexicon,
            generic_hints: false,
            programs: None,
        };
        assert!(owning::check(&s.project(), &tools).is_err());
    }
}

#[test]
fn what_sets_a_value_of_an_area_touches_it() {
    let hurry = clinic().edit(
        INFUSION,
        "  - on stop, Running becomes Done\n",
        "  - on stop, Running becomes Done\n  - on hurry, Running becomes Running, then set the rate to 300\n",
    );
    let j = decide(&clinic(), &hurry, &asked("ben", &[]));
    let because = lack(&j, "Dosing").touches[0].because.clone();
    assert_eq!(
        because.as_deref(),
        Some("it sets or leads to Treatment.rate")
    );
}

#[test]
fn a_model_that_does_not_read_can_be_repaired_and_not_made() {
    let broken = clinic().edit(INFUSION, "A Treatment has:", "A Treatment haz:");
    assert!(try_decide(&clinic(), &broken, &asked("ben", &["ada", "carla", "dora"])).is_err());
    let j = decide(&broken, &clinic(), &asked("ben", &[]));
    assert!(lacking(&j).contains(&"Dosing"), "{}", j.text());
    let j = decide(&broken, &clinic(), &asked("ben", &["ada", "carla"]));
    assert!(j.accepted(), "{}", j.text());
}
