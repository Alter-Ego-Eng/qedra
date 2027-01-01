//! `qed plan`: what a change will do, before it is made (step 64a). It puts
//! together what applying, comparing, generating and the policy of the project
//! find, and decides nothing itself. A plan is data
//! (`model/self/plan.tuml`); its sentences are in [`summary`].

use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_sql_postgres::migration::{self, Side, Sides};
use qed_mda::Profile;
use qed_model::ir::Model;
use qed_model::library::{Alteration, Change, Correction, ElementKind, Problem, Severity, Stake};
use qed_model::ownership::Enforcement;
use qed_model::plan::{
    CalledRoute, Check, Obstacle, Origin, Plan, PlannedChange, PlannedFile, PlannedMigration,
    PlannedModel, PlannedPatch, PlannedProfile, Relocation, Ruling, SavedObject, Source,
    TouchedRequirement, Unknown, Verification,
};
use qed_model::tuml::{self, original, patch_json};
use qed_model::{canonical, lowering, rules};
use qed_review::callers::{self, Platforms};
use qed_review::risk;

use crate::applying::{self, Moved, Notes, Options};
use crate::found::Found;
use crate::gate::Tools;
use crate::generating;
use crate::owning::{self, Judged};
use crate::{Asked as GateAsked, Error, Result, Workspace, contract, several, sha256};

pub mod lines;
mod saved;
pub mod summary;

/// What a kept plan says it is.
pub const FORMAT: &str = "qed.plan.v1";

/// What the model is to become.
#[derive(Debug, Clone, Copy)]
pub enum To<'a> {
    /// What these patches make of it: the name and the text of each.
    Patches(&'a [(String, String)]),
    /// This text, beside these models: those that the new state uses may
    /// have changed too.
    State(&'a str, &'a [(String, String)]),
}

/// A profile whose files are planned.
#[derive(Debug, Clone)]
pub struct Target {
    /// What `--profile` calls it: the name of its file.
    pub called: String,
    pub profile: Profile,
    /// The text it was read from.
    pub text: String,
    /// Whether it was asked for by name; one that was not is left out when
    /// the project has none of its files.
    pub named: bool,
}

/// What is asked policy of: the texts that would be written, by path.
pub type Judge<'a> = dyn Fn(&[(String, String)]) -> Result<Option<Judged>> + 'a;

/// The project around the models.
pub struct Around<'a> {
    /// What a file holds, none when it is not there.
    pub holds: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// What the policy of the project says of a change.
    pub judge: &'a Judge<'a>,
}

/// What `plan` gives: the plan, and what applying it writes.
#[derive(Debug, Clone)]
pub struct Planned {
    pub plan: Plan,
    /// The models, then the generated files: each with what it will hold,
    /// none for one that is removed.
    pub writes: Vec<(String, Option<Vec<u8>>)>,
    /// What was corrected in the patches, when asked.
    pub corrections: Vec<Correction>,
}

impl Planned {
    /// The object of the contract.
    pub fn json(&self) -> Result<String> {
        let fault = |e: serde_json::Error| Error::Fault(e.to_string());
        let mut run = contract::Run::new("plan", &self.plan.file);
        run.set("summary", summary::text(&self.plan)?.into());
        run.set(
            "corrections",
            serde_json::to_value(&self.corrections).map_err(fault)?,
        );
        run.set("plan", serde_json::to_value(&self.plan).map_err(fault)?);
        let mut problems = Vec::new();
        for o in self.plan.problems.iter().chain(&self.plan.policy_problems) {
            let mut p = serde_json::to_value(&o.problem).map_err(fault)?;
            p["severity"] = match o.problem.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            }
            .into();
            problems.push(p);
        }
        let mut out = run.result(problems.into());
        if self.plan.ruling == Ruling::NotJudged {
            out["passes"] = false.into();
            out["checked"] = false.into();
        }
        Ok(contract::text(&out))
    }
}

/// The text of a plan to keep: canonical JSON.
pub fn kept(plan: &Plan) -> Result<String> {
    canonical::to_string(plan).map_err(|e| Error::Fault(e.to_string()))
}

/// Whether a text is a kept plan, and not a patch.
pub fn is_plan(text: &str) -> bool {
    text.trim_start().starts_with('{')
        && serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| {
            v["format"]
                .as_str()
                .is_some_and(|f| f.starts_with("qed.plan."))
        })
}

/// A kept plan read. What it says is not believed: see [`since`].
pub fn read(name: &str, text: &str) -> Result<Plan> {
    let plan: Plan =
        canonical::from_str(text).map_err(|e| Error::unread(format!("{name}: no plan: {e}")))?;
    if plan.format != FORMAT {
        return Err(Error::unread(format!(
            "{name}: a plan of the format {:?}, and this qed reads {FORMAT}",
            plan.format
        )));
    }
    Ok(plan)
}

/// What the patches, or the new text, make of the model.
struct Outcome {
    ruling: Ruling,
    problems: Vec<Obstacle>,
    /// By path, the model's first; none when the change is refused.
    texts: Vec<(String, String)>,
    moved: Option<Moved>,
    applied: Vec<usize>,
}

/// What a change of the model at `file` will do. A change that is refused has
/// a plan too, which says what is wrong.
pub fn plan(
    ws: &Workspace,
    file: &str,
    to: To<'_>,
    fix: bool,
    targets: &[Target],
    around: &Around<'_>,
    tools: &Tools<'_>,
) -> Result<Planned> {
    let old_text = ws.text_if_any(file)?;
    let mut corrections = Vec::new();
    let patches: Vec<(String, String)> = match to {
        To::Patches(all) => all
            .iter()
            .map(|(name, text)| {
                let text = match (fix, &old_text) {
                    (true, Some(model)) => corrected(model, text, &mut corrections),
                    _ => text.clone(),
                };
                (name.clone(), text)
            })
            .collect(),
        To::State(..) => Vec::new(),
    };
    let then = match to {
        To::State(_, beside) => beside.iter().fold(ws.clone(), |ws, (n, t)| ws.with(n, t)),
        To::Patches(_) => ws.clone(),
    };
    let out = match to {
        To::Patches(_) => patched(ws, file, &patches, tools)?,
        To::State(text, _) => stated(&then, file, text, tools)?,
    };
    let mut plan = Plan {
        format: FORMAT.into(),
        file: file.to_string(),
        name: String::new(),
        change: String::new(),
        stores: true,
        ruling: out.ruling,
        problems: out.problems,
        patches: patches
            .iter()
            .enumerate()
            .map(|(i, (name, text))| PlannedPatch {
                name: name.clone(),
                text: text.clone(),
                applied: out.applied.contains(&i),
            })
            .collect(),
        state: match to {
            To::State(text, _) => Some(text.to_string()),
            To::Patches(_) => None,
        },
        models: Vec::new(),
        moved: out.moved.map(|m| Relocation {
            names: m.names,
            target: m.to,
        }),
        changes: Vec::new(),
        stored: Vec::new(),
        reworded: Vec::new(),
        profiles: Vec::new(),
        requirements: Vec::new(),
        checks: Vec::new(),
        decision: None,
        refuses: false,
        policy_problems: Vec::new(),
        unknown: Vec::new(),
        origin: Origin {
            version: env!("CARGO_PKG_VERSION").into(),
            gate: tools.gate.map(|g| g.name()),
            models: vec![Source {
                name: file.to_string(),
                digest: old_text.as_ref().map(|t| sha256::hex(t.as_bytes())),
            }],
            policy: None,
            profiles: Vec::new(),
            files: String::new(),
        },
    };
    let named = |text: &str| tuml::workspace::declared_name(text);
    plan.name = out
        .texts
        .first()
        .and_then(|(_, t)| named(t))
        .or_else(|| old_text.as_deref().and_then(named))
        .unwrap_or_default();
    if let Some(text) = &old_text {
        for m in ws.used(file, text)? {
            let json = kept_model(&m)?;
            plan.origin.models.push(Source {
                name: m.name,
                digest: Some(sha256::hex(json.as_bytes())),
            });
        }
    }
    let mut writes = Vec::new();
    if !out.texts.is_empty() {
        let after = (out.texts.iter()).fold(then, |ws, (n, t)| ws.with(n, t));
        for (path, text) in &out.texts {
            let there = ws.text_if_any(path)?;
            if there.as_ref() == Some(text) {
                continue;
            }
            plan.models.push(PlannedModel {
                path: path.clone(),
                alteration: match there {
                    Some(_) => Alteration::Changed,
                    None => Alteration::Added,
                },
                digest: sha256::hex(text.as_bytes()),
            });
            writes.push((path.clone(), Some(text.clone().into_bytes())));
        }
        compared(&mut plan, ws, &after, &out.texts, around, tools)?;
        generated(&mut plan, &mut writes, (ws, &after), targets, around, tools)?;
        let own = |p: &PlannedProfile| {
            let t = targets.iter().find(|t| t.profile.name == p.name);
            t.is_some_and(|t| t.profile.output.is_some())
        };
        plan.stores = plan.profiles.is_empty() || !plan.profiles.iter().all(own);
        if !plan.stores {
            plan.stored.clear();
        }
        still_unknown(&mut plan);
    }
    Ok(Planned {
        plan,
        writes,
        corrections,
    })
}

fn kept_model(m: &Model) -> Result<String> {
    canonical::to_string(m).map_err(|e| Error::Fault(e.to_string()))
}

/// The patch with what has one plausible correction corrected.
fn corrected(model: &str, patch: &str, corrections: &mut Vec<Correction>) -> String {
    if tuml::reply::refusal(patch).is_some() {
        return patch.to_string();
    }
    let text = patch_json::text_of(patch);
    // Its author's words are names of the model as they had read it.
    let read = original::as_read(model, &text).ok().flatten();
    let (fixed, made) = tuml::fix::auto_patch(read.as_deref().unwrap_or(model), &text);
    if made.is_empty() {
        return patch.to_string();
    }
    corrections.extend(made.into_iter().map(|f| Correction {
        title: f.title,
        line: f.pos.line.into(),
        column: f.pos.column.into(),
    }));
    fixed
}

fn patched(
    ws: &Workspace,
    file: &str,
    patches: &[(String, String)],
    tools: &Tools<'_>,
) -> Result<Outcome> {
    if let [(name, text)] = patches {
        let notes = &mut Notes::default();
        let options = Options::default();
        let done = match applying::apply(ws, file, (name, text), options, tools, notes) {
            Err(Error::Refused { problems, .. }) => {
                return Ok(refused(Ruling::NotRead, obstacles(problems, None)?));
            }
            done => done?,
        };
        if done.refusal.is_some() {
            return Ok(refused(Ruling::Declined, Vec::new()));
        }
        let ruling = ruled(
            &done.found,
            !done.conflicts.is_empty(),
            !done.texts.is_empty(),
        );
        return Ok(Outcome {
            problems: obstacles_of(&done.found, None, tools)?,
            applied: match done.texts.is_empty() {
                true => Vec::new(),
                false => vec![0],
            },
            ruling,
            texts: done.texts,
            moved: done.moved,
        });
    }
    if patches.is_empty() {
        return Err(Error::Misuse("a plan needs a patch, or a new state".into()));
    }
    let done = several::apply_several(ws, file, patches, false, tools)?;
    let mut problems = Vec::new();
    for h in &done.held {
        let name = patches[h.patch].0.clone();
        problems.extend(obstacles_of(&h.found, Some(name), tools)?);
    }
    problems.extend(obstacles_of(&done.found, None, tools)?);
    let ruling = match (done.applied.is_empty(), done.held.first()) {
        (true, Some(h)) => ruled(&h.found, !h.conflicts.is_empty(), false),
        _ => ruled(&done.found, false, true),
    };
    let texts = match done.applied.is_empty() || !done.found.no_error() {
        true => Vec::new(),
        false => vec![(file.to_string(), done.text)],
    };
    Ok(Outcome {
        ruling,
        problems: sorted(problems),
        texts,
        moved: None,
        applied: done.applied,
    })
}

/// The model as it is to be, read and shown to the gate.
fn stated(ws: &Workspace, file: &str, text: &str, tools: &Tools<'_>) -> Result<Outcome> {
    let after = ws.with(file, text);
    let done = match generating::checked(&after, file, tools) {
        Err(Error::Refused { problems, .. }) => {
            return Ok(refused(Ruling::NotRead, obstacles(problems, None)?));
        }
        done => done?,
    };
    Ok(Outcome {
        ruling: ruled(&done.found, false, true),
        problems: obstacles_of(&done.found, None, tools)?,
        texts: match done.found.no_error() {
            true => vec![(file.to_string(), text.to_string())],
            false => Vec::new(),
        },
        moved: None,
        applied: Vec::new(),
    })
}

fn refused(ruling: Ruling, problems: Vec<Obstacle>) -> Outcome {
    Outcome {
        ruling,
        problems,
        texts: Vec::new(),
        moved: None,
        applied: Vec::new(),
    }
}

fn ruled(found: &Found, conflicts: bool, texts: bool) -> Ruling {
    match found {
        _ if conflicts => Ruling::Conflicts,
        f if !f.unread.is_empty() => Ruling::NotRead,
        f if !f.no_error() || !texts => Ruling::Refused,
        f if f.asked == GateAsked::NoGate => Ruling::NotJudged,
        _ => Ruling::Accepted,
    }
}

fn obstacles_of(found: &Found, patch: Option<String>, tools: &Tools<'_>) -> Result<Vec<Obstacle>> {
    obstacles(contract::normalised(found.problems(tools.lexicon)), patch)
}

fn obstacles(list: Vec<serde_json::Value>, patch: Option<String>) -> Result<Vec<Obstacle>> {
    let catalogue = rules::all();
    let of = |problem: Problem| Obstacle {
        means: catalogue
            .iter()
            .find(|e| e.code == problem.rule)
            .map(|e| e.specification.clone()),
        patch: patch.clone(),
        problem,
    };
    let all = crate::library::problems(list)?;
    Ok(sorted(all.into_iter().map(of).collect()))
}

/// Errors first.
fn sorted(mut all: Vec<Obstacle>) -> Vec<Obstacle> {
    all.sort_by_key(|o| o.problem.severity != Severity::Error);
    all
}

/// What changes in the models, what it needs to be approved, and what the
/// requirements say of it.
fn compared(
    plan: &mut Plan,
    before: &Workspace,
    after: &Workspace,
    texts: &[(String, String)],
    around: &Around<'_>,
    tools: &Tools<'_>,
) -> Result<()> {
    let mut digests = Vec::new();
    for (at, (path, text)) in texts.iter().enumerate() {
        let used = after.used(path, text)?;
        let read = |text: &str, used: &[Model]| {
            tuml::parse_with(text, used).map_err(|e| Error::unread(format!("{path}: {e}")))
        };
        let new = read(text, &used)?;
        let old_text = before.text_if_any(path)?;
        let old = match &old_text {
            Some(old) => read(old, &before.used(path, old)?)?,
            // Compared with a model that has nothing in it.
            None => read(
                &format!("Model {}, version {}.\n", new.name, new.version),
                &[],
            )?,
        };
        // A move changes no element: where one is written is no part of it.
        if at == 0 && plan.moved.is_none() {
            let comparison = qed_review::compare(&old, &new).map_err(Error::unread)?;
            let hazards = risk::every_hazard(&comparison);
            plan.stored = qed_review::stored::stored(&comparison).map_err(Error::unread)?;
            let mut all: Vec<Model> = used.clone();
            all.extend(match &old_text {
                Some(old) => before.used(path, old)?,
                None => Vec::new(),
            });
            let mut changes =
                qed_review::data(&comparison, &hazards, &all).map_err(Error::unread)?;
            changes.extend(owning::untold(&comparison.followed, &new, &changes));
            plan.changes = changes.into_iter().map(planned).collect();
            plan.reworded = tuml::rewordings(old_text.as_deref().unwrap_or_default(), text, &all)
                .into_iter()
                .map(|r| r.declaration)
                .collect();
            let flat = |m: &Model| lowering::lower(&tuml::workspace::compose(m, &all));
            let (flat_old, flat_new) = (flat(&old), flat(&new));
            for (name, because) in qed_review::concerned(&old, &new).map_err(Error::unread)? {
                let of = |m: &Model| m.requirements.iter().find(|r| r.name == name).cloned();
                // As the tests see them: a machine with states inside others is
                // made flat, and what a requirement names with it.
                let evidence = match (of(&flat_new), of(&flat_old)) {
                    (Some(r), _) => qed_review::evidence(&flat_new, &r),
                    (None, Some(r)) => qed_review::evidence(&flat_old, &r),
                    (None, None) => continue,
                };
                plan.requirements.push(TouchedRequirement {
                    name,
                    because,
                    transitions: evidence.transitions.into_iter().collect(),
                    every_step: evidence.every_step,
                });
            }
        }
        digests.push((new.name.clone(), old_text.map(|_| old), new));
    }
    if let Some(judged) = (around.judge)(texts)? {
        plan.policy_problems = obstacles_of(&judged.found, None, tools)?;
        // What is missing is said by the decision.
        let approval = rules::OwnershipRule::WApproval.code();
        plan.policy_problems.retain(|o| o.problem.rule != approval);
        plan.refuses = !judged.accepted()
            && (judged.policy.as_ref()).is_some_and(|p| p.enforcement() == Enforcement::Refuses);
        plan.origin.policy = match &judged.policy {
            Some(p) => Some(sha256::hex(kept_model(p.model())?.as_bytes())),
            None => None,
        };
        plan.decision = judged.decision;
    }
    plan.change = match &plan.decision {
        Some(d) => d.change.clone(),
        None => owning::digest_of(&digests)?,
    };
    Ok(())
}

/// A change with the names a person knows its element by.
fn planned(change: Change) -> PlannedChange {
    let label = |e: &qed_model::library::Element| match change.kind {
        ElementKind::Transition => {
            tuml::names::transition_words(&e.id).unwrap_or_else(|| e.name.clone())
        }
        // One that is told by its identifier only (`Pump.Therapy`).
        ElementKind::StateMachine => tuml::names::last_segment(&e.name).to_string(),
        _ => e.name.clone(),
    };
    let first = change.old.as_ref().or(change.new.as_ref());
    PlannedChange {
        label: first.map(label).unwrap_or_default(),
        now: match change.alteration {
            Alteration::Renamed => change.new.as_ref().map(label),
            _ => None,
        },
        change,
    }
}

/// The files a profile gives, by path, and where they are; or why it gives
/// none.
#[derive(Default)]
struct Made {
    files: BTreeMap<String, Vec<u8>>,
    directory: Option<String>,
    refusal: Option<String>,
}

fn made(ws: &Workspace, file: &str, p: &Profile, tools: &Tools<'_>) -> Result<Made> {
    let model = p.output.is_none().then_some(file);
    let refused = |message: String| Made {
        refusal: Some(message),
        ..Made::default()
    };
    let g = match generating::generate(ws, p, model, tools) {
        Err(Error::Refused { message, .. } | Error::Misuse(message)) => {
            return Ok(refused(message));
        }
        g => g?,
    };
    match g.failed {
        Some(Error::Refused { message, .. } | Error::Misuse(message)) => {
            return Ok(refused(message));
        }
        Some(e) => return Err(e),
        None => {}
    }
    if g.refused.is_some() {
        let first = g.found.diagnostics.first();
        return Ok(refused(first.map_or_else(String::new, |d| {
            format!("{}: {}", d.element, d.message)
        })));
    }
    let base = match &p.output {
        Some(dir) => dir.trim_end_matches('/').to_string(),
        None => format!("generated/{}/{}", p.name, g.service),
    };
    let mut out = Made {
        directory: Some(base.clone()),
        ..Made::default()
    };
    for (id, files) in g.files {
        let base = match p.output {
            Some(_) => base.clone(),
            None => format!("{base}/{id}"),
        };
        for (path, bytes) in files {
            out.files.insert(format!("{base}/{path}"), bytes);
        }
    }
    Ok(out)
}

/// What generating again writes, for each profile.
fn generated(
    plan: &mut Plan,
    writes: &mut Vec<(String, Option<Vec<u8>>)>,
    (before, after): (&Workspace, &Workspace),
    targets: &[Target],
    around: &Around<'_>,
    tools: &Tools<'_>,
) -> Result<()> {
    // The model before passed its gate, or is what the change repairs.
    let quiet = Tools {
        gate: None,
        ..*tools
    };
    let there = plan.origin.models[0].digest.is_some();
    let mut held = String::new();
    for t in targets {
        let p = &t.profile;
        let old = match there {
            true => made(before, &plan.file, p, &quiet)?,
            false => Made::default(),
        };
        let new = made(after, &plan.file, p, tools)?;
        let paths: BTreeSet<&String> = old.files.keys().chain(new.files.keys()).collect();
        let now: BTreeMap<&String, Option<Vec<u8>>> = paths
            .into_iter()
            .map(|path| (path, (around.holds)(path)))
            .collect();
        if !t.named && now.values().all(Option::is_none) {
            continue;
        }
        plan.origin.profiles.push(Source {
            name: t.called.clone(),
            digest: Some(sha256::hex(t.text.as_bytes())),
        });
        let both = there && new.refusal.is_none() && old.refusal.is_none();
        let mut out = PlannedProfile {
            name: p.name.clone(),
            directory: new.directory.clone().or(old.directory.clone()),
            refusal: new.refusal.clone(),
            earlier_refusal: old.refusal.clone(),
            files: Vec::new(),
            routes: match both {
                true => routes((before, after), &plan.file, p)?,
                false => Vec::new(),
            },
            migration: match both {
                true => migration((before, after), &plan.file, p)?,
                false => None,
            },
            saved: match both {
                true => saved_objects((before, after), &plan.file, p)?,
                false => Vec::new(),
            },
        };
        for (path, holds) in now {
            let digest = holds.as_ref().map(|b| sha256::hex(b));
            held += &format!("{path} {}\n", digest.as_deref().unwrap_or("none"));
            let (was, will) = (old.files.get(path), new.files.get(path));
            // One that cannot be generated any more stays as it is.
            if new.refusal.is_some() || holds.as_ref() == will {
                continue;
            }
            let text = |b: Option<&Vec<u8>>| {
                b.map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default()
            };
            let (added, removed) = lines::delta(&text(holds.as_ref()), &text(will));
            let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
            out.files.push(PlannedFile {
                path: path.clone(),
                alteration: match (&holds, will) {
                    (None, _) => Alteration::Added,
                    (_, None) => Alteration::Removed,
                    _ => Alteration::Changed,
                },
                lines_added: count(added),
                lines_removed: count(removed),
                interface: lines::is_interface(path),
                edited: holds.is_some() && holds.as_ref() != was,
                follows: was != will,
                digest: will.map(|b| sha256::hex(b)),
            });
            writes.push((path.clone(), will.cloned()));
        }
        checks(plan, p, &out, after)?;
        plan.profiles.push(out);
    }
    plan.origin.files = sha256::hex(held.as_bytes());
    Ok(())
}

/// What old clients of the service meet, for a profile that generates one.
fn routes(
    (before, after): (&Workspace, &Workspace),
    file: &str,
    p: &Profile,
) -> Result<Vec<CalledRoute>> {
    if !p.cartridges.iter().any(|c| c == "rust-axum") {
        return Ok(Vec::new());
    }
    let (old, new) = (flat(before, file)?, flat(after, file)?);
    let comparison = qed_review::compare(&old, &new).map_err(Error::unread)?;
    let on = |m: &Model| qed_mda::lower(m, p).map_err(|e| Error::Fault(e.to_string()));
    let platforms = Platforms {
        was: &on(&old)?,
        followed: &on(&comparison.followed)?,
        will: &on(&new)?,
    };
    Ok(callers::routes(&comparison, platforms))
}

/// What changes the database, for a profile that has one.
fn migration(
    (before, after): (&Workspace, &Workspace),
    file: &str,
    p: &Profile,
) -> Result<Option<PlannedMigration>> {
    if !p.cartridges.iter().any(|c| c == "sql-postgres") {
        return Ok(None);
    }
    let (old, new) = (flat(before, file)?, flat(after, file)?);
    let comparison = qed_review::compare(&old, &new).map_err(Error::unread)?;
    let on = |m: &Model| qed_mda::lower(m, p).map_err(|e| Error::Fault(e.to_string()));
    let (was, followed, will) = (on(&old)?, on(&comparison.followed)?, on(&new)?);
    let side = |model, platform| Side { model, platform };
    migration::migration(Sides {
        was: side(&old, &was),
        followed: side(&comparison.followed, &followed),
        will: side(&new, &will),
    })
    .map_err(|e| Error::Fault(e.to_string()))
}

/// What older firmware saved, for a profile that generates C for a device.
fn saved_objects(
    (before, after): (&Workspace, &Workspace),
    file: &str,
    p: &Profile,
) -> Result<Vec<SavedObject>> {
    if !p.cartridges.iter().any(|c| c == "c-embedded") {
        return Ok(Vec::new());
    }
    let (old, new) = (flat(before, file)?, flat(after, file)?);
    let comparison = qed_review::compare(&old, &new).map_err(Error::unread)?;
    saved::saved(&comparison).map_err(|e| Error::Fault(e.to_string()))
}

/// A model with those it uses, as generators read it: states inside others
/// made flat.
fn flat(ws: &Workspace, file: &str) -> Result<Model> {
    let used = ws.used(file, &ws.text(file)?)?;
    let whole = tuml::workspace::compose(&ws.model(file)?, &used);
    Ok(lowering::lower(&whole))
}

/// The tests and proofs of the files that change.
fn checks(plan: &mut Plan, p: &Profile, out: &PlannedProfile, after: &Workspace) -> Result<()> {
    let Some(base) = &out.directory else {
        return Ok(());
    };
    if p.output.is_some() {
        return Ok(());
    }
    let changes = |id: &str| {
        let dir = format!("{base}/{id}/");
        out.files
            .iter()
            .any(|f| f.follows && f.path.starts_with(&dir))
    };
    let events = (after.model(&plan.file)?.classes)
        .iter()
        .any(|c| c.statemachine.is_some());
    let mut put = |verification, directory: String, runs: Option<&str>| {
        let command = runs.map(|c| format!("qed {c} {directory} --model {}", plan.file));
        plan.checks.push(Check {
            verification,
            profile: p.name.clone(),
            directory,
            command,
        });
    };
    if changes("c-embedded") {
        if events {
            put(
                Verification::ConformanceTests,
                base.clone(),
                Some("conform"),
            );
            put(Verification::Agreement, base.clone(), Some("agree"));
        }
        put(
            Verification::ContractProofs,
            format!("{base}/c-embedded"),
            None,
        );
    }
    if changes("rust-no-std") && events {
        put(
            Verification::ConformanceTests,
            format!("{base}/rust-no-std"),
            Some("conform"),
        );
    }
    if changes("verilog") {
        if events {
            put(Verification::Agreement, base.clone(), Some("agree"));
        }
        put(Verification::CircuitProofs, format!("{base}/verilog"), None);
    }
    Ok(())
}

/// What qed does not know, and this change asks.
fn still_unknown(plan: &mut Plan) {
    let hazards = || plan.changes.iter().flat_map(|c| &c.change.hazards);
    let stake = |s: Stake| hazards().any(|h| h.stake == s);
    let mut files = plan.profiles.iter().flat_map(|p| &p.files);
    let mut out = Vec::new();
    if stake(Stake::Data) && plan.stores {
        out.push(Unknown::StoredData);
    }
    if stake(Stake::Interface) || files.any(|f| f.interface && f.follows) {
        out.push(Unknown::Callers);
    }
    if !plan.checks.is_empty() || !plan.requirements.is_empty() {
        out.push(Unknown::Evidence);
    }
    if plan.profiles.is_empty() {
        out.push(Unknown::Files);
    }
    plan.unknown = out;
}

/// Why a kept plan is not the one this project gives now, in the order to
/// tell it; none: it is the same.
pub fn since(kept: &Plan, now: &Plan) -> Vec<String> {
    if kept == now {
        return Vec::new();
    }
    let (a, b) = (&kept.origin, &now.origin);
    let mut out = Vec::new();
    let mut sources = |what: &str, a: &[Source], b: &[Source]| {
        for x in a {
            if !b.contains(x) {
                out.push(format!("{what}{} has changed", x.name));
            }
        }
        for y in b.iter().filter(|y| !a.iter().any(|x| x.name == y.name)) {
            out.push(format!("{what}{} is new", y.name));
        }
    };
    sources("the model ", &a.models, &b.models);
    sources("the profile ", &a.profiles, &b.profiles);
    if a.policy != b.policy {
        out.push("the policy of the project has changed".into());
    }
    if a.version != b.version {
        out.push(format!(
            "it was made by qed {}, and this is {}",
            a.version, b.version
        ));
    } else if a.gate != b.gate {
        out.push("another gate answers".into());
    }
    if out.is_empty() && a.files != b.files {
        out.push("the generated files have changed".into());
    }
    if out.is_empty() {
        out.push(match kept.change == now.change {
            true => "the plan does not say what its patches do: it was edited, or qed makes another one since".into(),
            false => "the change is another one: the plan was edited, or other models of the project have changed".into(),
        });
    }
    out
}
