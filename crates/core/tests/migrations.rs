//! The migration of each pair of models in `model/fixtures/migrations` (step
//! 64c): what the plan says of its steps and its statements, both ways, are
//! the files beside them. `scripts/check-migrations.py` runs the same ones on
//! a real PostgreSQL. `QED_BLESS=1` writes the files.

use std::path::Path;

use qed_core::planning::{self, Around, Target, To, summary};
use qed_core::{Gate, Limit, Question, Result, Tools, Workspace};
use qed_model::lexicon::Lexicon;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Accepts;

impl Gate for Accepts {
    fn name(&self) -> String {
        "a gate of the tests".into()
    }
    fn ask(&self, _: Question, _: &str, _: Option<&Limit>) -> Result<String> {
        Ok("[]".into())
    }
}

/// The plan from one state to another, for a profile with a database.
fn plan(old: &str, new: &str) -> qed_model::plan::Plan {
    let ws = Workspace::new([("m.tuml", old)]);
    let around = Around {
        holds: &|_| None,
        judge: &|_| Ok(None),
    };
    let lexicon = Lexicon::load();
    let tools = Tools {
        gate: Some(&Accepts),
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    let text = std::fs::read_to_string(format!("{ROOT}/profiles/local.toml")).unwrap();
    let target = Target {
        called: "local".into(),
        profile: qed_mda::Profile::parse(&text).unwrap(),
        text,
        named: true,
    };
    let to = To::State(new, &[]);
    planning::plan(&ws, "m.tuml", to, false, &[target], &around, &tools)
        .unwrap()
        .plan
}

/// The lines of a report under one title.
fn section(report: &str, title: &str) -> String {
    let from = report
        .find(title)
        .unwrap_or_else(|| panic!("{title}\n{report}"));
    let rest = &report[from + title.len()..];
    let lines = rest.trim_start_matches([':', '\n']);
    lines.split("\n\n").next().unwrap().trim_end().to_string() + "\n"
}

fn same(path: &Path, text: &str, wrong: &mut Vec<String>) {
    if std::env::var_os("QED_BLESS").is_some() {
        std::fs::write(path, text).unwrap();
    } else if std::fs::read_to_string(path).unwrap_or_default() != text {
        wrong.push(format!("{}:\n{text}", path.display()));
    }
}

#[test]
fn migrations_are_those_beside_their_models() {
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for d in std::fs::read_dir(format!("{ROOT}/model/fixtures/migrations")).unwrap() {
        let dir = d.unwrap().path();
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let p = plan(&read("before.tuml"), &read("after.tuml"));
        let m = p.profiles[0].migration.as_ref();
        let m = m.unwrap_or_else(|| panic!("{}: {:?}", dir.display(), p.profiles[0].refusal));
        same(&dir.join("forward.sql"), &m.forward, &mut wrong);
        same(&dir.join("back.sql"), &m.back, &mut wrong);
        let told = section(&summary::report(&p).unwrap(), "Migration of the database");
        same(&dir.join("steps.txt"), &told, &mut wrong);
        seen += 1;
    }
    assert!(seen > 7, "{seen}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_change_that_the_database_does_not_see_has_no_migration() {
    let old = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 100\n";
    let new = format!("{old}\nRule \"some\" for a Sale:\n  the total is greater than 0.\n");
    assert!(plan(old, &new).profiles[0].migration.is_none());
}

#[test]
fn a_version_that_stays_is_told() {
    let old = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 100\n";
    let new = old.replace("100", "200");
    let report = summary::report(&plan(old, &new)).unwrap();
    let told = section(&report, "Migration of the database");
    assert!(
        told.starts_with("- the version of the model is the same"),
        "{told}"
    );
}
