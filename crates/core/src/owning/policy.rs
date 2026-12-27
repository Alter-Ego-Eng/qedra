//! A policy read from its model (`model/self/ownership.tuml`), what is wrong
//! with it, and what its areas hold in a state of the project.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::instances::Datum;
use qed_model::ir::{Diagnostic, Instance, Model, Severity};
use qed_model::objects;
use qed_model::ownership::{Area, Enforcement, Matter, Need, Person, Policy as Own};
use qed_model::rules::OwnershipRule;
use qed_model::tuml::{self, workspace};

use super::project::Project;
use crate::contract;
use crate::found::Found;
use crate::gate::Tools;
use crate::report::Sources;
use crate::{Error, Result};

/// A part of a policy with the name of its instance.
#[derive(Debug, Clone)]
pub(super) struct Named<T> {
    pub name: String,
    pub is: T,
}

/// A policy that passes the gate.
#[derive(Debug, Clone)]
pub struct Policy {
    pub(super) model: Model,
    pub(super) people: Vec<Named<Person>>,
    pub(super) areas: Vec<Named<Area>>,
    pub(super) needs: Vec<(Named<Need>, Vec<String>)>,
    pub(super) own: Named<Own>,
    /// What the gate warns of.
    pub(super) found: Found,
}

/// What a text says as a policy: whether it is one, and not a model of the
/// project that happens to have the name of the file.
pub fn is_policy(text: &str) -> bool {
    workspace::uses_of(text).iter().any(|u| u == "Ownership")
}

pub(super) fn diagnostic(
    rule: OwnershipRule,
    severity: Severity,
    element: &str,
    message: String,
    hint: Option<&str>,
) -> Diagnostic {
    Diagnostic {
        element: element.to_string(),
        rule: rule.code(),
        severity,
        message,
        hint: hint.map(str::to_string),
    }
}

/// The instances a slot names.
fn links(i: &Instance, feature: &str) -> Vec<String> {
    let slot = i.slots.iter().find(|s| s.feature == feature);
    let items = match slot.map(|s| &s.value) {
        Some(Datum::ListDatum { items }) => items.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let names = items.into_iter().filter_map(|d| match d {
        Datum::ObjectDatum { instance } => Some(instance.clone()),
        _ => None,
    });
    names.collect()
}

/// Accounts are compared without their capitals, as the places that check
/// them do.
pub(super) fn account(a: &str) -> String {
    a.to_ascii_lowercase()
}

/// Whether a text is written as an account (`An Account is text …` of the
/// model): for one that comes from outside a model.
pub(super) fn is_account(a: &str) -> bool {
    let of = |c: char| c.is_ascii_alphanumeric() || "-_.@+[]".contains(c);
    (1..=100).contains(&a.len()) && a.chars().all(of)
}

impl Policy {
    /// The policy in `text`, called `file`. It must read, pass the gate and
    /// have one `Policy`: one that does not decides nothing.
    pub fn read(file: &str, text: &str, tools: &Tools<'_>) -> Result<Policy> {
        let refused = |message: String| {
            let d = diagnostic(
                OwnershipRule::WPolicy,
                Severity::Error,
                file,
                message.clone(),
                None,
            );
            Error::Refused {
                message: format!("{file}: {message}"),
                problems: contract::normalised(
                    Found::located(vec![d], crate::Asked::Not, &Sources::default())
                        .problems(tools.lexicon),
                ),
            }
        };
        // The words of a policy are qed's own, whatever a file beside it says.
        let own = workspace::shipped("Ownership").unwrap_or_default();
        let own = tuml::parse(own).map_err(Error::unread)?;
        let used = [own];
        let (model, map) =
            tuml::parse_all_with(text, &used).map_err(|e| Error::unread_all(file, &e))?;
        if model.uses != ["Ownership"] {
            return Err(refused(
                "a policy starts with `Model Owners, version 1, uses Ownership.` and uses no other model".into(),
            ));
        }
        let whole = workspace::compose(&model, &used);
        let sources = Sources {
            model: Some((file, text)),
            patch: None,
            map: Some(&map),
        };
        let found = Found::gate(tools.model(&whole)?, &sources);
        if !found.no_error() {
            let first = found
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error);
            return Err(Error::Refused {
                message: format!(
                    "the policy {file} does not pass the gate: {}",
                    first.map_or("", |d| d.message.as_str())
                ),
                problems: contract::normalised(found.problems(tools.lexicon)),
            });
        }
        let of = |class: &'static str| model.instances.iter().filter(move |i| i.class == class);
        fn all<'i, T: serde::de::DeserializeOwned>(
            whole: &Model,
            list: impl Iterator<Item = &'i Instance>,
        ) -> std::result::Result<Vec<Named<T>>, String> {
            list.map(|i| {
                Ok(Named {
                    name: i.name.clone(),
                    is: objects::read(whole, &i.name)?,
                })
            })
            .collect()
        }
        let read = || -> std::result::Result<Policy, String> {
            let mut policies: Vec<Named<Own>> = all(&whole, of("Policy"))?;
            let own = match (policies.pop(), policies.len()) {
                (Some(own), 0) => own,
                (None, _) => {
                    return Err(
                        "it has no Policy: say with `The Policy Ours has:` who approves a change of the policy itself".into(),
                    );
                }
                (Some(_), more) => return Err(format!("it has {} Policies, not one", more + 1)),
            };
            let needs: Vec<Named<Need>> = all(&whole, of("Need"))?;
            Ok(Policy {
                people: all(&whole, of("Person"))?,
                areas: all(&whole, of("Area"))?,
                needs: needs
                    .into_iter()
                    .zip(of("Need").map(|i| links(i, "Need.areas")))
                    .collect(),
                own,
                model: model.clone(),
                found: found.clone(),
            })
        };
        read().map_err(refused)
    }

    /// The policy as a model.
    pub(crate) fn model(&self) -> &Model {
        &self.model
    }

    /// What `qed apply` does with a change that is not accepted.
    pub fn enforcement(&self) -> Enforcement {
        self.own.is.enforcement.clone()
    }

    /// Whether `qed change` writes a change that is not accepted.
    pub fn writes_unapproved(&self) -> bool {
        self.own.is.writes_unapproved
    }

    /// The person of an account.
    pub(super) fn person(&self, of: &str) -> Option<&Person> {
        let of = account(of);
        let mut all = self.people.iter().map(|p| &p.is);
        all.find(|p| account(&p.account) == of)
    }

    /// The needs of an area.
    pub(super) fn needs_of<'p>(&'p self, area: &'p str) -> impl Iterator<Item = &'p Named<Need>> {
        let mut all = self.needs.iter();
        std::iter::from_fn(move || {
            all.by_ref()
                .find(|(_, areas)| areas.is_empty() || areas.iter().any(|a| a == area))
                .map(|(n, _)| n)
        })
    }

    /// What is wrong with the policy on the models of `project`, and what
    /// deserves a look.
    pub(super) fn check(&self, project: &Project) -> Result<Vec<Diagnostic>> {
        use OwnershipRule as W;
        let mut out = Vec::new();
        let mut put = |rule: W, severity, element: &str, message: String, hint: Option<&str>| {
            out.push(diagnostic(rule, severity, element, message, hint));
        };
        let mut accounts: BTreeMap<String, &str> = BTreeMap::new();
        for p in &self.people {
            if let Some(other) = accounts.insert(account(&p.is.account), &p.name) {
                put(
                    W::WAccount,
                    Severity::Error,
                    &p.name,
                    format!(
                        "{other} and {} have the same account {}",
                        p.name, p.is.account
                    ),
                    Some("write one Person for each account"),
                );
            }
        }
        for a in &self.areas {
            for (rule, message, hint) in self.scope(&a.is, project)?.wrong {
                put(rule, Severity::Error, &a.name, message, hint.as_deref());
            }
            if self.needs_of(&a.name).next().is_none() {
                put(
                    W::WNeedless,
                    Severity::Warning,
                    &a.name,
                    format!(
                        "no need applies to the area {}: anybody changes it alone",
                        a.name
                    ),
                    Some("write a Need for it, such as one with `- matters: AnyChange`"),
                );
            }
        }
        let mut able = |element: &str,
                        may: BTreeSet<String>,
                        asked: i64,
                        persons: bool,
                        of: &str| {
            let (n, who) = (
                may.len() as i64,
                if persons { "people" } else { "accounts" },
            );
            let there = match n {
                0 => "nobody may approve".to_string(),
                1 => format!("only one of the {who} may approve"),
                n => format!("only {n} {who} may approve"),
            };
            if n < asked {
                put(
                    W::WApprovers,
                    Severity::Error,
                    element,
                    format!(
                        "{of} asks for {asked} {}, and {there}: no change could be accepted",
                        plural(asked, "approval")
                    ),
                    Some(
                        "ask for fewer approvals, or name more people; an agent does not count where a person is asked for",
                    ),
                );
            } else if n == asked {
                let names: Vec<String> = may.into_iter().collect();
                put(
                    W::WProposer,
                    Severity::Warning,
                    element,
                    format!(
                        "{of} asks for {asked} {}, and {there}: a change that {} proposes cannot be approved",
                        plural(asked, "approval"),
                        listed(&names, "or")
                    ),
                    Some("name one more"),
                );
            }
        };
        for (n, areas) in &self.needs {
            let named = |a: &&Named<Area>| areas.is_empty() || areas.contains(&a.name);
            let mut each: Vec<(String, BTreeSet<String>)> = Vec::new();
            if n.is.teams.is_empty() {
                for a in self.areas.iter().filter(named) {
                    let of = format!("the need {} of the area {}", n.name, a.name);
                    each.push((of, approvers(&n.is, &a.is)));
                }
            } else {
                let may = members(&n.is.teams, n.is.persons_only);
                each.push((format!("the need {}", n.name), may));
            }
            for (of, may) in each {
                able(&n.name, may, n.is.approvals, n.is.persons_only, &of);
            }
        }
        let own = &self.own;
        able(
            &own.name,
            members(&own.is.teams, true),
            own.is.approvals,
            true,
            "a change of the policy",
        );
        for (i, (n, areas)) in self.needs.iter().enumerate() {
            let set = |m: &[Matter]| m.iter().map(Matter::name).collect::<BTreeSet<_>>();
            let same = |(o, others): &&(Named<Need>, Vec<String>)| {
                let (a, b): (BTreeSet<_>, BTreeSet<_>) =
                    (areas.iter().collect(), others.iter().collect());
                a == b
                    && set(&o.is.matters) == set(&n.is.matters)
                    && members(&o.is.teams, false) == members(&n.is.teams, false)
            };
            if let Some((o, _)) = self.needs[..i].iter().find(same) {
                put(
                    W::WRepeated,
                    Severity::Warning,
                    &n.name,
                    format!(
                        "the needs {} and {} are about the same: both hold, so the one that asks for more decides",
                        o.name, n.name
                    ),
                    Some("keep one of them"),
                );
            }
        }
        Ok(out)
    }

    /// What an area holds in a state of the project.
    pub(super) fn scope(&self, a: &Area, project: &Project) -> Result<Scope> {
        let mut scope = Scope {
            model: a.model.clone(),
            parts: None,
            wrong: Vec::new(),
        };
        let Some(name) = &a.model else {
            return Ok(scope);
        };
        let paths = project.paths_of(name);
        if paths.is_empty() {
            scope.wrong.push((
                OwnershipRule::WModel,
                format!("there is no model {name}: until there is, this area holds every model"),
                Some("write the name that the model declares (`Model Pump, version 1.`); after a change of it, change the policy with it".into()),
            ));
            scope.model = None;
            return Ok(scope);
        }
        if a.elements.is_empty() && a.requirements.is_empty() {
            return Ok(scope);
        }
        let mut parts = BTreeSet::new();
        let mut found: BTreeSet<&String> = BTreeSet::new();
        let mut alike: BTreeMap<&String, String> = BTreeMap::new();
        for path in paths {
            let read = match project.model(path) {
                Err(Error::Refused { message, .. }) => {
                    scope.wrong.push((
                        OwnershipRule::WModel,
                        format!("the model {name} does not read, so until it does this area holds every model: {message}"),
                        None,
                    ));
                    scope.model = None;
                    return Ok(scope);
                }
                read => read?,
            };
            for e in tuml::elements(&read.model).map_err(Error::unread)? {
                if e.kind == tuml::ElementKind::Model {
                    continue;
                }
                let said = qed_review::written(&e);
                let spoken = match &said.owner {
                    Some(o) => format!("{o}.{}", said.name),
                    None => said.name.clone(),
                };
                for n in &a.elements {
                    if *n == said.id || *n == spoken {
                        parts.insert(said.id.clone());
                        found.insert(n);
                    } else if n.eq_ignore_ascii_case(&said.id) || n.eq_ignore_ascii_case(&spoken) {
                        alike.insert(n, said.id.clone());
                    }
                }
            }
            let all = &read.model.requirements;
            let mut todo: Vec<&str> = Vec::new();
            for n in &a.requirements {
                for r in all.iter().filter(|r| r.name == *n || r.id == *n) {
                    todo.push(&r.id);
                    found.insert(n);
                }
            }
            while let Some(id) = todo.pop() {
                if !parts.insert(id.to_string()) {
                    continue;
                }
                for r in all.iter().filter(|r| r.id == id) {
                    parts.extend(r.satisfied_by.iter().cloned());
                }
                let finer = all.iter().filter(|r| r.refines.iter().any(|x| x == id));
                todo.extend(finer.map(|r| r.id.as_str()));
            }
        }
        scope.parts = Some(parts);
        let kinds = [("element", &a.elements), ("requirement", &a.requirements)];
        for (kind, n) in kinds
            .iter()
            .flat_map(|(k, all)| all.iter().map(move |n| (k, n)))
        {
            if found.contains(n) {
                continue;
            }
            scope.wrong.push((
                OwnershipRule::WElement,
                format!("{name} has no {kind} \"{n}\": until it has, this area holds the whole model"),
                Some(match alike.get(n) {
                    Some(id) => format!("write \"{id}\""),
                    None => "write its identifier (`Pump.rate`), as `qed diff --format json` gives it, or its name (`Pump.alarm count`); after a change of a name, change the policy with it".to_string(),
                }),
            ));
        }
        if scope.wrong.iter().any(|w| w.0 == OwnershipRule::WElement) {
            scope.parts = None;
        }
        Ok(scope)
    }
}

/// What an area holds.
pub(super) struct Scope {
    /// None: every model.
    pub model: Option<String>,
    /// The identifiers of the elements, each with its parts; none: all.
    pub parts: Option<BTreeSet<String>>,
    pub wrong: Vec<(OwnershipRule, String, Option<String>)>,
}

/// The accounts of the members of teams.
pub(super) fn members(teams: &[qed_model::ownership::Team], persons: bool) -> BTreeSet<String> {
    let all = teams.iter().flat_map(|t| &t.members);
    all.filter(|p| !persons || !p.agent)
        .map(|p| account(&p.account))
        .collect()
}

/// The accounts that may approve what a need asks of an area.
pub(super) fn approvers(n: &Need, a: &Area) -> BTreeSet<String> {
    let teams = if n.teams.is_empty() {
        &a.teams
    } else {
        &n.teams
    };
    members(teams, n.persons_only)
}

pub(super) fn plural(n: i64, one: &str) -> String {
    if n == 1 {
        one.to_string()
    } else {
        format!("{one}s")
    }
}

/// `a, b or c`.
pub(super) fn listed(names: &[String], word: &str) -> String {
    match names {
        [] => "nobody".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}
