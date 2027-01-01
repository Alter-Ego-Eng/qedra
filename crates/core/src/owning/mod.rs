//! Who may change what (steps 61f and 63d): the policy of a project, written
//! as a model of instances of `model/self/ownership.tuml`, and one decision
//! on a change, for every way a change comes in.
//!
//! The decision is a function of the project before, the project after, who
//! proposed the change and who approved it. The policy that judges is the one
//! before; the kinds of change are those of `qed diff` ([`crate::comparing`]
//! reads the same comparison); the two states are compared as wholes, however
//! many patches lie between them. Who somebody is, is not known here:
//! accounts are taken as they are given.

mod policy;
mod project;
mod record;

use std::collections::BTreeSet;

use qed_model::ir::{Diagnostic, Model, Sensitivity, Severity};
use qed_model::library::{Alteration, Change, ElementKind, Stake, Strictness};
use qed_model::ownership::{Decision, Ignored, Lack, Matter, Touch};
use qed_model::rules::OwnershipRule;
use serde_json::json;

pub use policy::{Policy, is_policy};
pub use project::Project;
pub(crate) use project::untold;
pub use record::{Asked, Given, approve, propose, recorded, reviewed};

use crate::contract::Run;
use crate::found::Found;
use crate::gate::{Tools, canonical_text};
use crate::report::Format;
use crate::{Error, Result, sha256};
use policy::{Scope, account, approvers, diagnostic, is_account, listed, members, plural};
use project::{Made, Pair, ids};

/// Where a project keeps its policy, unless it says otherwise.
pub const FILE: &str = "owners.tuml";

/// What was decided.
#[derive(Debug, Clone)]
pub struct Judged {
    /// None: there is no policy before the change, so that anybody may make
    /// it, as in a project without one.
    pub decision: Option<Decision>,
    /// What is wrong with the policy as the change leaves it, and a problem
    /// for everything that lacks.
    pub found: Found,
    /// The policy before.
    pub policy: Option<Policy>,
}

impl Judged {
    pub fn accepted(&self) -> bool {
        self.decision.as_ref().is_none_or(|d| d.accepted)
    }

    /// The object of the contract, or the same in sentences.
    pub fn render(&self, run: &mut Run, format: Format, tools: &Tools<'_>) -> Result<String> {
        if format == Format::Json {
            run.set("accepted", json!(self.accepted()));
            run.set("decision", self.json()?);
            return Ok(self.found.render(format, run, tools.lexicon));
        }
        Ok(self.text())
    }

    pub fn json(&self) -> Result<serde_json::Value> {
        serde_json::to_value(&self.decision).map_err(|e| Error::Fault(e.to_string()))
    }

    /// How many things lack: at least one when the change is not accepted.
    pub fn lacks(&self) -> usize {
        match &self.decision {
            Some(d) if !d.accepted => d.lacks.len().max(1),
            _ => 0,
        }
    }

    /// What still lacks, and why, in sentences.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let Some(d) = &self.decision else {
            return "no policy: anybody may make this change\n".into();
        };
        for l in d.lacks.iter().chain(&d.met) {
            out += &format!("{}\n", l.sentence);
            for t in &l.touches {
                out += &format!("  - {}: {}", t.model, t.sentence);
                if let Some(b) = &t.because {
                    out += &format!(" ({b})");
                }
                out.push('\n');
            }
        }
        for i in &d.ignored {
            out += &format!("not counted: {} {}\n", i.account, i.sentence);
        }
        let approval = OwnershipRule::WApproval.code();
        for p in self.found.diagnostics.iter().filter(|p| p.rule != approval) {
            let severity = match p.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            out += &format!("{severity}[{}] {}: {}\n", p.rule, p.element, p.message);
            if let Some(h) = &p.hint {
                out += &format!("  hint: {h}\n");
            }
        }
        out += match (d.accepted, d.lacks.is_empty()) {
            (true, _) => "accepted: the policy asks for nothing more\n",
            (false, false) => "not accepted yet\n",
            (false, true) => "not accepted: the change leaves the policy wrong\n",
        };
        out += &format!("change: {}\n", d.change);
        out
    }
}

/// The policy of a project alone, on its models: what is wrong with it.
pub fn check(project: &Project, tools: &Tools<'_>) -> Result<Found> {
    let Some((file, text)) = &project.policy else {
        return Err(Error::Misuse(format!(
            "there is no policy: write one in {FILE}, or name it with --policy"
        )));
    };
    let policy = Policy::read(file, text, tools)?;
    let mut found = policy.found.clone();
    add(&mut found, policy.check(project)?);
    Ok(found)
}

fn add(found: &mut Found, more: Vec<Diagnostic>) {
    found.locations.extend(more.iter().map(|_| None));
    found.diagnostics.extend(more);
}

/// Whether the change from `before` to `after` may be made.
pub fn decide(
    before: &Project,
    after: &Project,
    asked: &Asked,
    tools: &Tools<'_>,
) -> Result<Judged> {
    // A file of that name that is no policy asks for nothing.
    let judges = before.policy.as_ref().filter(|(_, t)| is_policy(t));
    let becomes = after.policy.as_ref().filter(|(_, t)| is_policy(t));
    let read = |p: &(String, String)| Policy::read(&p.0, &p.1, tools);
    let old = judges.map(read).transpose()?;
    let mut found = Found::default();
    let new = match becomes {
        Some(p) if Some(p) != judges => match read(p) {
            Ok(new) => Some(new),
            // The change leaves a policy that decides nothing.
            Err(Error::Refused { message, .. }) => {
                let rule = OwnershipRule::WPolicy;
                let d = diagnostic(rule, Severity::Error, &p.0, message, None);
                add(&mut found, vec![d]);
                None
            }
            Err(e) => return Err(e),
        },
        Some(_) => old.clone(),
        None => None,
    };
    if let Some(new) = &new {
        // What was wrong before is not this change's fault.
        let known = match &old {
            Some(old) => old.check(before)?,
            None => Vec::new(),
        };
        let mut wrong = new.check(after)?;
        wrong.retain(|d| !known.contains(d) && (d.severity == Severity::Error || old.is_none()));
        add(&mut found, wrong);
    }
    let Some(policy) = old else {
        return Ok(Judged {
            decision: None,
            found,
            policy: None,
        });
    };
    if asked.proposers.is_empty() && !asked.approvals.is_empty() {
        return Err(Error::Misuse(
            "approvals are given, and not who proposed the change (--by): nobody approves their own".into(),
        ));
    }
    // One spelled in another way would approve their own change.
    if let Some(odd) = asked.proposers.iter().find(|p| !is_account(p)) {
        return Err(Error::Misuse(format!(
            "{odd:?} is no account: letters, digits and -_.@+[] only"
        )));
    }
    let pairs = project::changes(before, after)?;
    let digest = digest(&pairs, &policy, new.as_ref(), becomes)?;
    let mut given = counted(&policy, asked, &digest);
    let mut all: Vec<Lack> = Vec::new();
    let same = new.as_ref().is_some_and(|n| n.model == policy.model);
    if !same {
        let own = &policy.own;
        let touch = Touch {
            model: policy.model.name.clone(),
            element: policy.model.name.clone(),
            sentence: match (becomes, &new) {
                (None, _) => "remove the policy".into(),
                _ => "change the policy".into(),
            },
            because: None,
        };
        let may = members(&own.is.teams, true);
        let subject = ("the policy", None);
        let asks = (own.is.approvals, true);
        all.push(lack(subject, asks, may, vec![touch], &mut given, asked));
    }
    for area in &policy.areas {
        let scope = policy.scope(&area.is, before)?;
        let touched: Vec<(&Made, Option<String>, BTreeSet<&'static str>)> = pairs
            .iter()
            .flat_map(|p| p.made.iter().map(move |m| (p, m)))
            .filter_map(|(p, m)| {
                let because = scope.touches(p, m)?;
                Some((m, because, matters(p, m)))
            })
            .collect();
        for need in policy.needs_of(&area.name) {
            let about =
                |of: &BTreeSet<&'static str>| need.is.matters.iter().any(|m| of.contains(m.name()));
            let touches: Vec<Touch> = touched
                .iter()
                .filter(|(_, _, of)| about(of))
                .map(|(m, because, _)| Touch {
                    model: m.models.iter().next().cloned().unwrap_or_default(),
                    element: ids(&m.change).into_iter().next().unwrap_or_default(),
                    sentence: m.change.sentence.clone(),
                    because: because.clone(),
                })
                .collect();
            if touches.is_empty() {
                continue;
            }
            let may = approvers(&need.is, &area.is);
            let subject = (area.name.as_str(), Some(need.name.as_str()));
            let asks = (need.is.approvals, need.is.persons_only);
            all.push(lack(subject, asks, may, touches, &mut given, asked));
        }
    }
    let (met, lacks): (Vec<Lack>, Vec<Lack>) = all
        .into_iter()
        .partition(|l| l.given.len() as i64 >= l.approvals);
    for l in &lacks {
        let element = l.touches.first().map_or("", |t| t.element.as_str());
        let d = diagnostic(
            OwnershipRule::WApproval,
            Severity::Error,
            element,
            l.sentence.clone(),
            None,
        );
        add(&mut found, vec![d]);
    }
    let accepted = found.no_error();
    let decision = Decision {
        accepted,
        change: digest,
        proposers: asked.proposers.clone(),
        lacks,
        met,
        ignored: given.ignored(),
    };
    Ok(Judged {
        decision: Some(decision),
        found,
        policy: Some(policy),
    })
}

/// Which change this is: the models that change and the policy, in both
/// states, by what they say and not by how it is laid out.
fn digest(
    pairs: &[Pair],
    old: &Policy,
    new: Option<&Policy>,
    text: Option<&(String, String)>,
) -> Result<String> {
    let models = pairs.iter().map(|p| {
        Ok(json!([
            p.name,
            json_of(p.old.as_ref().map(|r| &r.model))?,
            json_of(p.new.as_ref().map(|r| &r.model))?,
        ]))
    });
    let policy = match new {
        Some(new) => json_of(Some(&new.model))?,
        // One that does not read is told by its text.
        None => json!(text.map(|t| &t.1)),
    };
    hashed(
        models.collect::<Result<Vec<_>>>()?,
        json!([json_of(Some(&old.model))?, policy]),
    )
}

/// The same of the models that change in a project without a policy: the
/// name of each, what it was, if it was there, and what it is.
pub(crate) fn digest_of(models: &[(String, Option<Model>, Model)]) -> Result<String> {
    let mut models: Vec<_> = models
        .iter()
        .filter(|(_, a, b)| a.as_ref() != Some(b))
        .collect();
    models.sort_by(|a, b| a.0.cmp(&b.0));
    let each = models
        .into_iter()
        .map(|(name, old, new)| Ok(json!([name, json_of(old.as_ref())?, json_of(Some(new))?])));
    hashed(each.collect::<Result<Vec<_>>>()?, json!([null, null]))
}

fn json_of(m: Option<&Model>) -> Result<serde_json::Value> {
    match m {
        Some(m) => serde_json::to_value(m).map_err(|e| Error::Fault(e.to_string())),
        None => Ok(json!(null)),
    }
}

fn hashed(models: Vec<serde_json::Value>, policy: serde_json::Value) -> Result<String> {
    let all = json!({"format": "qed.may.v1", "models": models, "policy": policy});
    Ok(sha256::hex(canonical_text(&all)?.as_bytes()))
}

/// The approvals that may count, and why others do not.
struct Counted {
    /// The account, whether it is an agent's, and whether it counted.
    valid: Vec<(String, bool, bool)>,
    ignored: Vec<Ignored>,
}

fn counted(policy: &Policy, asked: &Asked, digest: &str) -> Counted {
    let mut out = Counted {
        valid: Vec::new(),
        ignored: Vec::new(),
    };
    let mut ignore = |account: &str, sentence: &str| {
        out.ignored.push(Ignored {
            account: account.to_string(),
            sentence: sentence.to_string(),
        });
    };
    for (account, why) in &asked.ignored {
        ignore(account, why);
    }
    for g in &asked.approvals {
        let who = account(&g.account);
        if g.change.as_ref().is_some_and(|c| c != digest) {
            ignore(
                &g.account,
                "approved another change, or this one before it was edited",
            );
        } else if asked.proposers.iter().any(|p| account(p) == who) {
            ignore(
                &g.account,
                "proposed this change, and nobody approves their own",
            );
        } else {
            match policy.person(&who) {
                None => ignore(&g.account, "is not in the policy"),
                Some(p) if !out.valid.iter().any(|v| v.0 == who) => {
                    out.valid.push((who, p.agent || g.program, false));
                }
                Some(_) => {}
            }
        }
    }
    out
}

impl Counted {
    fn ignored(self) -> Vec<Ignored> {
        let mut out = self.ignored;
        for (account, agent, counted) in self.valid {
            if !counted {
                out.push(Ignored {
                    account,
                    sentence: match agent {
                        true => "is an agent, and does not count here".into(),
                        false => "answers for nothing that still needs an approval".into(),
                    },
                });
            }
        }
        out
    }
}

/// What a need asks for, with the approvals that count for it.
fn lack(
    (area, need): (&str, Option<&str>),
    (approvals, persons_only): (i64, bool),
    may: BTreeSet<String>,
    touches: Vec<Touch>,
    given: &mut Counted,
    asked: &Asked,
) -> Lack {
    let mut by = Vec::new();
    for (account, agent, counted) in &mut given.valid {
        if may.contains(account) && !(persons_only && *agent) {
            *counted = true;
            by.push(account.clone());
        }
    }
    let candidates: Vec<String> = may
        .into_iter()
        .filter(|a| !by.contains(a) && !asked.proposers.iter().any(|p| account(p) == *a))
        .collect();
    let where_ = match need {
        Some(need) => format!("the area {area} ({need})"),
        None => format!("{area} itself"),
    };
    let left = approvals - by.len() as i64;
    let sentence = if left <= 0 {
        format!("{where_}: approved by {}", listed(&by, "and"))
    } else {
        let of = if persons_only {
            "people, not agents"
        } else {
            "those who answer for it"
        };
        let mut s = format!(
            "{where_} needs {approvals} {} of {of}",
            plural(approvals, "approval")
        );
        if !by.is_empty() {
            s += &format!("; {} approved", listed(&by, "and"));
        }
        if (candidates.len() as i64) < left {
            s += "; not enough of them can approve this change";
        }
        s + &format!(": {left} more, from {}", listed(&candidates, "or"))
    };
    Lack {
        area: area.to_string(),
        need: need.map(str::to_string),
        approvals,
        given: by,
        candidates,
        persons_only,
        touches,
        sentence,
    }
}

/// Whether an identifier is an element or a part of it.
fn under(id: &str, of: &str) -> bool {
    let rest = id.strip_prefix(of);
    rest.is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
}

impl Scope {
    fn is_of(&self, model: &str) -> bool {
        self.model.as_ref().is_none_or(|m| m == model)
    }

    /// Whether the area holds an element, by its identifier before the
    /// change.
    fn holds(&self, id: &str) -> bool {
        match &self.parts {
            Some(parts) => parts.iter().any(|p| under(id, p)),
            None => true,
        }
    }

    /// Whether a change touches the area: none, or why when the area does not
    /// name what changes.
    fn touches(&self, pair: &Pair, m: &Made) -> Option<Option<String>> {
        if m.models.iter().any(|n| self.is_of(n)) {
            let ids = ids(&m.change);
            // An element added under a new name is told by the old one.
            let before = |id: &String| renamed_from(pair, id);
            if ids
                .iter()
                .any(|id| self.holds(id) || self.holds(&before(id)))
            {
                return Some(None);
            }
            if m.everywhere {
                return Some(Some("it holds for the whole model".into()));
            }
            let linked = [
                ElementKind::Right,
                ElementKind::Association,
                ElementKind::AssociationEnd,
            ];
            let named = m.names.iter().find(|n| {
                let part = m.change.kind == ElementKind::Right && self.holds_part_of(n);
                part || self.holds(n) || self.holds(&before(n))
            });
            let set = m
                .sets
                .iter()
                .find(|n| self.holds(n) || self.holds(&before(n)));
            if let Some(n) = set {
                return Some(Some(format!("it sets or leads to {n}")));
            }
            if let Some(n) = named.filter(|_| linked.contains(&m.change.kind)) {
                return Some(Some(format!("it is about {n}")));
            }
        }
        let reader = m
            .readers
            .iter()
            .find(|r| self.is_of(&r.model) && self.holds(&r.id));
        reader.map(|r| Some(format!("{} reads it", r.id)))
    }

    fn holds_part_of(&self, id: &str) -> bool {
        let parts = self.parts.iter().flatten();
        parts.into_iter().any(|p| under(p, id))
    }
}

/// An identifier with the names that a rename or a move gave undone, the
/// longest first.
fn renamed_from(pair: &Pair, id: &str) -> String {
    let mut best: Option<(&str, &str)> = None;
    for m in &pair.made {
        let (Some(old), Some(new)) = (&m.change.old, &m.change.new) else {
            continue;
        };
        if old.id != new.id
            && under(id, &new.id)
            && best.is_none_or(|(_, n)| n.len() < new.id.len())
        {
            best = Some((&old.id, &new.id));
        }
    }
    match best {
        Some((old, new)) => format!("{old}{}", &id[new.len()..]),
        None => id.to_string(),
    }
}

/// What a change is about, by the names of the matters.
fn matters(pair: &Pair, m: &Made) -> BTreeSet<&'static str> {
    use ElementKind as K;
    let c: &Change = &m.change;
    let stake = |s: Stake| c.hazards.iter().any(|h| h.stake == s);
    let kind = |all: &[K]| all.contains(&c.kind);
    let gone = matches!(c.alteration, Alteration::Removed | Alteration::Moved);
    let new = c.alteration == Alteration::Added;
    let mut out = BTreeSet::from([Matter::AnyChange.name()]);
    let mut put = |is: bool, m: Matter| {
        if is {
            out.insert(m.name());
        }
    };
    put(
        kind(&[K::Requirement, K::Scenario, K::Examples]),
        Matter::RequirementChange,
    );
    put(kind(&[K::Right, K::Actor]), Matter::RightChange);
    put(c.alteration == Alteration::Removed, Matter::Removal);
    put(personal(pair, m), Matter::PersonalData);
    if c.wording {
        return out;
    }
    let renamed = c.alteration == Alteration::Renamed;
    // What a rule or a condition says is also what its words mean.
    let meaning = kind(&[
        K::DerivedValue,
        K::Operation,
        K::Query,
        K::TextKind,
        K::Choice,
        K::Enumeration,
    ]);
    let models = [&pair.old, &pair.new];
    let guards = |id: &str| {
        let models = models.iter().copied().flatten().map(|r| &r.model);
        let mut classes = models.flat_map(|m| &m.classes);
        classes.any(|c| {
            c.invariants.iter().any(|i| i.id == id)
                || c.statemachine
                    .iter()
                    .flat_map(|s| &s.transitions)
                    .any(|t| t.id == id)
        })
    };
    put(true, Matter::AnyMeaning);
    put(
        stake(Stake::Safety)
            || (kind(&[K::Rule]) && !new && !renamed)
            || (meaning && m.readers.iter().any(|r| guards(&r.id))),
        Matter::SafetyRule,
    );
    put(stake(Stake::Data), Matter::StoredData);
    put(
        stake(Stake::Interface) || m.readers.iter().any(|r| !m.models.contains(&r.model)),
        Matter::InterfaceChange,
    );
    let wider = |d: &qed_model::library::Difference| {
        let bounds = [
            "range",
            "length",
            "minimumLength",
            "multiplicity",
            "maximum",
        ];
        bounds.contains(&d.property.as_str()) && d.effect == Some(Strictness::Looser)
    };
    let widens = c
        .hazards
        .iter()
        .any(|h| h.sentence.starts_with("removes the range"));
    put(
        kind(&[K::Attribute, K::TextKind])
            && !new
            && !gone
            && (c.differences.iter().any(wider) || widens),
        Matter::WiderRange,
    );
    put(
        stake(Stake::Behaviour)
            || kind(&[
                K::Transition,
                K::State,
                K::StateAction,
                K::StateMachine,
                K::Operation,
                K::Query,
            ]),
        Matter::Behaviour,
    );
    out
}

/// Whether a change is of personal data or a secret, or of what gives one.
fn personal(pair: &Pair, m: &Made) -> bool {
    let models = [&pair.old, &pair.new].into_iter().flatten();
    let models: Vec<&Model> = models
        .flat_map(|r| std::iter::once(&r.model).chain(&r.used))
        .collect();
    let mut marked: BTreeSet<&str> = BTreeSet::new();
    let of = |s: &Option<Sensitivity>| s.is_some();
    for model in &models {
        let formats = model.formats.iter().filter(|f| of(&f.sensitivity));
        marked.extend(formats.map(|f| f.id.as_str()));
        for a in model.classes.iter().flat_map(|c| &c.attrs) {
            if of(&a.sensitivity) {
                marked.insert(&a.id);
            }
        }
    }
    let is = |id: &str| marked.iter().any(|p| *p == id);
    let holds = |id: &str| marked.iter().any(|p| under(p, id));
    let right = m.change.kind == ElementKind::Right;
    let gives = [
        ElementKind::DerivedValue,
        ElementKind::Operation,
        ElementKind::Query,
    ];
    ids(&m.change).iter().any(|id| is(id))
        || (right && m.names.iter().any(|n| holds(n)))
        || (gives.contains(&m.change.kind) && m.names.iter().any(|n| is(n)))
}
