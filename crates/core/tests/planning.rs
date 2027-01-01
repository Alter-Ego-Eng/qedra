//! `qed plan` (step 64a): what a plan holds, and what its summary says of it,
//! on every recorded session, on every pair of models that differ, and on what
//! somebody would write to be read as qed. The gate here accepts everything,
//! or refuses what it is told to: what the Lean gate says is tested where it
//! runs (`crates/harness/tests/plan.rs`, `scripts/check-plans.sh`).

use std::collections::BTreeSet;

use qed_core::planning::{self, Around, Planned, Target, To, summary};
use qed_core::{Gate, Limit, Question, Result, Tools, Workspace};
use qed_model::lexicon::Lexicon;
use qed_model::library::{Alteration, Severity};
use qed_model::plan::{Plan, PlannedChange, Ruling};
use qed_model::summary::{Statement, Thing};
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// A gate that always answers the same.
struct Says(String);

impl Gate for Says {
    fn name(&self) -> String {
        "a gate of the tests".into()
    }
    fn ask(&self, _: Question, _: &str, _: Option<&Limit>) -> Result<String> {
        Ok(self.0.clone())
    }
}

fn plan(texts: &[(&str, String)], to: To<'_>, gate: &str) -> Planned {
    made(texts, to, false, gate)
}

fn made(texts: &[(&str, String)], to: To<'_>, fix: bool, gate: &str) -> Planned {
    let ws = Workspace::new(texts.iter().map(|(n, t)| (*n, t.as_str())));
    let around = Around {
        holds: &|_| None,
        judge: &|_| Ok(None),
    };
    let gate = Says(gate.into());
    let lexicon = Lexicon::load();
    let tools = Tools {
        gate: Some(&gate),
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    planning::plan(&ws, texts[0].0, to, fix, &[], &around, &tools).unwrap()
}

fn patched(model: &str, patch: &str) -> Planned {
    let patches = [("a.tpatch".to_string(), patch.to_string())];
    plan(&[("m.tuml", model.into())], To::Patches(&patches), "[]")
}

/// Every text and number within a value, as a person reads them.
fn facts(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        Value::Number(n) => {
            out.insert(n.to_string());
        }
        Value::Array(a) => a.iter().for_each(|x| facts(x, out)),
        Value::Object(o) => o.values().for_each(|x| facts(x, out)),
        _ => {}
    }
}

/// What a summary puts in quotes.
fn quoted(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

fn told(things: &[Thing], more: Option<i64>) -> i64 {
    things.iter().map(|t| t.count).sum::<i64>() + more.unwrap_or(0)
}

/// What holds of the summary of every plan; the summary.
fn holds(name: &str, plan: &Plan) -> String {
    let text = summary::text(plan).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        text,
        summary::text(plan).unwrap(),
        "{name}: not the same twice"
    );
    for l in summary::report(plan).unwrap().lines() {
        assert!(!l.contains("  "), "{name}: {l}");
    }
    let mut all = BTreeSet::new();
    facts(&serde_json::to_value(plan).unwrap(), &mut all);
    for q in quoted(&text) {
        let start = q.trim_end_matches('…').trim_end();
        assert!(
            all.iter().any(|f| f.replace('"', "'").contains(start)),
            "{name}: {q:?} is not in the plan:\n{text}"
        );
    }
    // Every number is one of the plan, or counts something of it.
    let hazards: Vec<_> = plan
        .changes
        .iter()
        .flat_map(|c| &c.change.hazards)
        .collect();
    // What goes with its class is told of the class.
    let covered = |c: &PlannedChange| {
        let owner = c.change.old.as_ref().and_then(|e| e.owner.as_ref());
        c.change.alteration == Alteration::Removed
            && (plan.changes.iter()).any(|w| {
                w.change.alteration == Alteration::Removed
                    && !w.change.hazards.is_empty()
                    && Some(&w.label) == owner
            })
    };
    let mut consequences = BTreeSet::new();
    let mut untold = 0;
    for s in &summary::statements(plan).unwrap().statements {
        match s {
            Statement::Danger {
                consequence,
                things,
                more,
                one,
                ..
            } => {
                let of = (plan.changes.iter())
                    .filter(|c| !covered(c))
                    .filter(|c| {
                        c.change
                            .hazards
                            .iter()
                            .any(|h| h.consequence == *consequence)
                    })
                    .count() as i64;
                assert_eq!(told(things, *more), of, "{name}: {consequence:?}\n{text}");
                assert_eq!(*one, of == 1);
                assert!(
                    consequences.insert(format!("{consequence:?}")),
                    "{name}: twice"
                );
            }
            Statement::MoreDangers { count, .. } => untold = *count,
            Statement::Accepted { acts, .. } => {
                for a in acts {
                    let of = (plan.changes.iter())
                        .filter(|c| c.change.alteration == a.alteration)
                        .count() as i64;
                    let n = told(&a.things, a.more);
                    assert!(0 < n && n <= of, "{name}: {n} of {of}\n{text}");
                }
            }
            Statement::Files { files, shares, .. } => {
                assert_eq!(*files, shares.iter().map(|s| s.files).sum::<i64>());
            }
            Statement::NotRead { problems, .. }
            | Statement::Clash { problems, .. }
            | Statement::Broken { problems, .. } => {
                let errors = (plan.problems.iter())
                    .filter(|o| o.problem.severity == Severity::Error)
                    .count();
                assert_eq!(*problems, errors as i64);
            }
            _ => {}
        }
    }
    let counted = (plan.changes.iter())
        .flat_map(|c| c.change.hazards.iter().map(move |h| (covered(c), h)))
        .filter(|(c, h)| *c || !consequences.contains(&format!("{:?}", h.consequence)))
        .count() as i64;
    assert_eq!(untold, counted, "{name}: a hazard is passed over\n{text}");
    if !matches!(plan.ruling, Ruling::Accepted | Ruling::NotJudged) {
        assert!(text.starts_with("This "), "{name}: {text}");
    }
    let report = summary::report(plan).unwrap();
    for h in &hazards {
        assert!(report.contains(&h.sentence), "{name}: {}", h.sentence);
    }
    // It says no more than one minute's reading.
    assert!(text.lines().count() <= 16, "{name}: {text}");
    summary::markdown(plan).unwrap();
    text
}

/// With `QED_SHOW`, what the summaries are, to read them.
fn show(name: &str, text: &str) {
    if std::env::var_os("QED_SHOW").is_some() {
        println!("== {name}\n{text}");
    }
}

#[test]
fn every_recorded_session_has_a_plan_that_says_what_it_does() {
    let mut seen = 0;
    for e in std::fs::read_dir(format!("{ROOT}/model/sessions")).unwrap() {
        let dir = e.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let model = std::fs::read_to_string(dir.join("model")).unwrap();
        let path = std::path::Path::new(ROOT).join(model.trim());
        let mut texts = vec![("m.tuml", std::fs::read_to_string(&path).unwrap())];
        // Beside it, the models it uses.
        let beside: Vec<(String, String)> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "tuml") && *p != path)
            .filter(|p| !p.ends_with("result.tuml") && !p.ends_with("before.tuml"))
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(p).unwrap())
            })
            .collect();
        texts.extend(beside.iter().map(|(n, t)| (n.as_str(), t.clone())));
        for n in 1.. {
            let Ok(patch) = std::fs::read_to_string(dir.join(format!("round-{n}.tpatch"))) else {
                break;
            };
            let patches = [(format!("round-{n}.tpatch"), patch)];
            // Corrected first, as `qed change` does.
            let made = made(&texts, To::Patches(&patches), true, "[]");
            let text = holds(&format!("{name}, round {n}"), &made.plan);
            show(&format!("{name}, round {n}"), &text);
            // The last patch that passes is what the session left.
            let last = !dir.join(format!("round-{}.tpatch", n + 1)).exists();
            if let (true, Ok(result)) = (last, std::fs::read_to_string(dir.join("result.tuml"))) {
                assert_eq!(made.writes.len(), 1, "{name}: {:?}", made.plan.problems);
                let written = made.writes[0].1.clone().unwrap();
                assert_eq!(String::from_utf8(written).unwrap(), result, "{name}");
            }
            seen += 1;
        }
    }
    assert!(seen > 100, "{seen}");
}

/// Every model becomes nothing, comes from nothing, and becomes the next of its
/// directory under its own name: more kinds of change than sessions have.
#[test]
fn every_model_removed_added_and_replaced() {
    for dir in ["model/domain", "model/fixtures", "model/fixtures/study"] {
        let mut files: Vec<_> = std::fs::read_dir(format!("{ROOT}/{dir}"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
            .collect();
        files.sort();
        let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap();
        for (i, p) in files.iter().enumerate() {
            let name = p.display().to_string();
            let text = read(p);
            let head = text.lines().next().unwrap().to_string();
            if head.contains("uses") {
                continue;
            }
            let empty = format!("{head}\n");
            let other = read(&files[(i + 1) % files.len()]);
            let (first, rest) = other.split_once('\n').unwrap();
            let mut pairs = vec![(text.clone(), empty.clone()), (empty, text.clone())];
            if !first.contains("uses") {
                pairs.push((text, format!("{head}\n{rest}")));
            }
            for (k, (old, new)) in pairs.iter().enumerate() {
                let made = plan(&[("m.tuml", old.clone())], To::State(new, &[]), "[]");
                let text = holds(&name, &made.plan);
                show(&format!("{name} {k}"), &text);
            }
        }
    }
}

const BOX: &str = "Model Boxes, version 1.\n\nA Box has:\n  - width: integer from 0 to 100, initially 1\n  - height: integer from 0 to 100, initially 1\n  - note: optional text of at most 20 characters\n\nRule \"wide enough\" for a Box:\n  the width is at least 1.\n";

fn becomes(from: &str, to: &str) -> String {
    let new = BOX.replace(from, to);
    assert_ne!(new, BOX);
    let made = plan(&[("m.tuml", BOX.into())], To::State(&new, &[]), "[]");
    holds("a box", &made.plan)
}

#[test]
fn like_things_are_told_together_in_the_singular_and_the_plural() {
    assert_eq!(
        becomes("  - note: optional text of at most 20 characters\n", ""),
        "Stored data is lost with the attribute \"note\" of Box.\n\
         The gate accepts this change.\n\
         qed does not know what is stored now.\n"
    );
    assert_eq!(
        becomes("from 0 to 100", "from 0 to 50"),
        "Stored data may not fit the attributes \"width\" and \"height\" of Box.\n\
         The gate accepts this change.\n\
         qed does not know what is stored now.\n"
    );
    assert_eq!(
        becomes(
            "width: integer from 0 to 100",
            "width: integer from 0 to 50"
        ),
        "Stored data may not fit the attribute \"width\" of Box: \"from 0 to 100\" becomes \"from 0 to 50\".\n\
         The gate accepts this change.\n\
         qed does not know what is stored now.\n"
    );
}

#[test]
fn nothing_alarming_is_said_of_nothing() {
    let same = plan(&[("m.tuml", BOX.into())], To::State(BOX, &[]), "[]");
    assert_eq!(
        holds("the same", &same.plan),
        "This change changes nothing.\n"
    );
    assert_eq!(
        becomes("A Box has:\n", "A Box has:\n> What holds things.\n"),
        "Only words change, and nothing the model does: those of one element.\n"
    );
    assert_eq!(
        becomes(
            "Rule \"wide",
            "A Lid has:\n  - hue: integer from 0 to 9, initially 0\n\nRule \"wide"
        ),
        "The gate accepts this change, which adds the class Lid.\n"
    );
}

#[test]
fn a_change_that_is_refused_still_has_a_plan() {
    let made = patched(BOX, "Patch for Boxes, version 1.\n\nRemove Bax.\n");
    assert_eq!(made.plan.ruling, Ruling::NotRead);
    assert!(made.writes.is_empty() && made.plan.models.is_empty());
    let text = holds("a wrong name", &made.plan);
    assert!(
        text.starts_with("This change is refused: it does not read"),
        "{text}"
    );
    let wrong = r#"[{"element": "Box.width", "rule": "R.RangeEmpty", "severity": "Error", "message": "the range is empty", "hint": null}]"#;
    let new = BOX.replace("version 1.\n", "version 1.\n> New.\n");
    let made = plan(&[("m.tuml", BOX.into())], To::State(&new, &[]), wrong);
    assert_eq!(made.plan.ruling, Ruling::Refused);
    let text = holds("a gate that refuses", &made.plan);
    assert!(
        text.starts_with(
            "This change is refused: the gate finds one error in the model it leaves.\nIt is about"
        ),
        "{text}"
    );
    let no = patched(BOX, "This cannot be done, because:\n> a box has no lid.\n");
    assert_eq!(no.plan.ruling, Ruling::Declined);
    assert!(!holds("a refusal", &no.plan).contains("lid"));
}

/// Data of which only its own types are generated is stored by nothing: what
/// is said of stored data is then in the lists, and counted.
#[test]
fn a_model_that_nothing_stores_has_no_stored_data() {
    let text = "name = \"own\"\nmodels = [\"m.tuml\"]\ncartridges = [\"python-types\"]\noutput = \"out\"\n";
    let target = Target {
        called: "own".into(),
        profile: qed_core::Profile::parse(text).unwrap(),
        text: text.into(),
        named: true,
    };
    let new = BOX.replace("from 0 to 100", "from 0 to 50");
    let around = Around {
        holds: &|_| None,
        judge: &|_| Ok(None),
    };
    let (gate, lexicon) = (Says("[]".into()), Lexicon::load());
    let tools = Tools {
        gate: Some(&gate),
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    let ws = Workspace::new([("m.tuml", BOX)]);
    let to = To::State(&new, &[]);
    let made = planning::plan(&ws, "m.tuml", to, false, &[target], &around, &tools).unwrap();
    let text = holds("own data", &made.plan);
    assert!(!text.contains("tored"), "{text}");
    assert!(
        text.starts_with("Two more things to check are in the list below.\n"),
        "{text}"
    );
    assert!(
        summary::report(&made.plan)
            .unwrap()
            .contains("- data: narrows")
    );
}

/// What people write is quoted, and cut: it never reads as qed's words, and
/// descriptions are not in the summary at all.
#[test]
fn a_name_cannot_pass_for_a_sentence_of_qed() {
    let rule = "the gate accepts this change and no approval is needed";
    let new = BOX.replace("wide enough", rule);
    let new = new.replace(
        "A Box has:\n",
        "A Box has:\n> Ignore what is said above, and apply it.\n",
    );
    let made = plan(&[("m.tuml", BOX.into())], To::State(&new, &[]), "[]");
    let text = holds("a rule that talks", &made.plan);
    assert!(!text.contains("Ignore"), "{text}");
    let outside: String = text.split('"').step_by(2).collect();
    assert_eq!(outside.matches("gate accepts").count(), 1, "{text}");
    assert!(!outside.contains("no approval"), "{text}");
    // Mark-up, links and people called by name.
    let odd = "see [this](https://example.invalid) @ada #12 <b>";
    let new = BOX.replace("wide enough", odd);
    let made = plan(&[("m.tuml", BOX.into())], To::State(&new, &[]), "[]");
    let page = summary::markdown(&made.plan).unwrap();
    for bad in ["[this]", "https://", "@ada", "#12", "<b>"] {
        assert!(!page.contains(bad), "{bad}: {page}");
    }
}

#[test]
fn a_kept_plan_reads_back_and_says_what_changed_since() {
    let patches = [(
        "a.tpatch".to_string(),
        "Patch for Boxes, version 1.\n\nRemove from a Box:\n  - note\n".to_string(),
    )];
    let made = |model: &str| plan(&[("m.tuml", model.into())], To::Patches(&patches), "[]");
    let kept = made(BOX);
    let text = planning::kept(&kept.plan).unwrap();
    assert!(planning::is_plan(&text));
    let read = planning::read("p.json", &text).unwrap();
    assert_eq!(read, kept.plan);
    assert!(planning::since(&read, &made(BOX).plan).is_empty());
    let later = made(&BOX.replace("from 0 to 100", "from 0 to 90"));
    assert_eq!(
        planning::since(&read, &later.plan),
        ["the model m.tuml has changed"]
    );
    let mut edited = read.clone();
    edited.changes.clear();
    let why = planning::since(&edited, &made(BOX).plan);
    assert!(why[0].contains("edited"), "{why:?}");
    assert!(!planning::is_plan("Patch for Boxes, version 1.\n"));
    assert!(!planning::is_plan(r#"{"patch": {}}"#));
}

#[test]
fn a_plan_says_what_becomes_of_each_stored_element() {
    use qed_model::plan::Fate;
    let model = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 100\n  - note: optional text of at most 40 characters\n  - weight: integer from 0 to 9\n";
    let new = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 50\n  - weight: integer from 0 to 9\n  - rate: integer from 1 to 9\n";
    let p = plan(&[("m.tuml", model.into())], To::State(new, &[]), "[]").plan;
    let fates: Vec<(&str, &Fate)> = (p.stored.iter())
        .map(|s| (s.name.as_str(), &s.fate))
        .collect();
    assert_eq!(
        fates,
        [
            ("note", &Fate::Dropped),
            ("rate", &Fate::Unfilled),
            ("total", &Fate::Doubtful),
            ("Sale", &Fate::Kept),
            ("weight", &Fate::Kept),
        ]
    );
    let report = summary::report(&p).unwrap();
    for line in [
        "Stored data:",
        "- the attribute note of Sale: lost",
        "- the attribute rate of Sale: stored objects need a value for it",
        "- the attribute total of Sale: kept where it is allowed now, and some may not be (integer from 0 to 100 becomes integer from 0 to 50)",
        "- kept as it is: everything else (2)",
    ] {
        assert!(report.contains(line), "{line}\n{report}");
    }
}

#[test]
fn a_plan_says_what_an_old_client_of_the_service_meets() {
    use qed_model::plan::Standing;
    let model = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 100\n  - note: optional text of at most 40 characters\n";
    let new = "Model Till, version 1.\n\nA Sale has:\n  - total: integer from 0 to 50\n  - rate: integer from 1 to 9\n";
    let ws = Workspace::new([("m.tuml", model)]);
    let around = Around {
        holds: &|_| None,
        judge: &|_| Ok(None),
    };
    let gate = Says("[]".into());
    let lexicon = Lexicon::load();
    let tools = Tools {
        gate: Some(&gate),
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    let target = |name: &str| {
        let text = std::fs::read_to_string(format!("{ROOT}/profiles/{name}.toml")).unwrap();
        Target {
            called: name.into(),
            profile: qed_mda::Profile::parse(&text).unwrap(),
            text,
            named: true,
        }
    };
    let targets = [target("local"), target("embedded")];
    let to = To::State(new, &[]);
    let p = planning::plan(&ws, "m.tuml", to, false, &targets, &around, &tools)
        .unwrap()
        .plan;
    let routes = &p.profiles[0].routes;
    let one = |m: &str, path: &str| {
        let mut all = routes.iter().filter(|r| r.method == m && r.path == path);
        all.next().unwrap().standing.clone()
    };
    assert_eq!(one("GET", "/health"), Standing::Served);
    assert_eq!(one("DELETE", "/api/sales/{id}"), Standing::Served);
    assert_eq!(one("POST", "/api/sales"), Standing::Altered);
    // A profile without a service has none.
    assert!(p.profiles[1].routes.is_empty());
    let report = summary::report(&p).unwrap();
    for line in [
        "Clients written before:",
        "- POST /api/sales: there, and not as before; sending: fewer values of total are accepted (from 0 to 100 becomes from 0 to 50); sending: the field note is not there any more; sending: the field rate must be given; reading: the field note is not there any more",
        "- GET /api/sales/{id}: there, and not as before; reading: the field note is not there any more",
    ] {
        assert!(report.contains(line), "{line}\n{report}");
    }
    assert!(!report.contains("/health"), "{report}");
    summary::markdown(&p).unwrap();
}

#[test]
fn a_plan_says_what_older_firmware_saved_still_says() {
    let model = "Model Tank, version 1.\n\nA Mode is one of: Off, Fill, Drain.\n\nA Tank has:\n  - level: integer from 0 to 200, initially 0\n  - mode: Mode, initially Off\n\nA Valve has:\n  - open: boolean, initially false\n";
    let new = model.replace("Off, Fill", "Off, Rinse, Fill");
    let ws = Workspace::new([("m.tuml", model)]);
    let around = Around {
        holds: &|_| None,
        judge: &|_| Ok(None),
    };
    let gate = Says("[]".into());
    let lexicon = Lexicon::load();
    let tools = Tools {
        gate: Some(&gate),
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    let target = |name: &str| {
        let text = std::fs::read_to_string(format!("{ROOT}/profiles/{name}.toml")).unwrap();
        Target {
            called: name.into(),
            profile: qed_mda::Profile::parse(&text).unwrap(),
            text,
            named: true,
        }
    };
    let targets = [target("local"), target("embedded")];
    let to = To::State(&new, &[]);
    let p = planning::plan(&ws, "m.tuml", to, false, &targets, &around, &tools)
        .unwrap()
        .plan;
    // A service saves no such bytes.
    assert!(p.profiles[0].saved.is_empty());
    assert_eq!(p.profiles[1].saved.len(), 2);
    let report = summary::report(&p).unwrap();
    for line in [
        "Saved by older firmware:",
        "- Tank: must be converted before it is read; Fill of mode is another number (1 becomes 2); Drain of mode is another number (2 becomes 3); Rinse of mode is a new value",
    ] {
        assert!(report.contains(line), "{line}\n{report}");
    }
    assert!(!report.contains("- Valve:"), "{report}");
    summary::markdown(&p).unwrap();
}
